//! SC1 of ROADMAP 88.2 (D-13, 88.2-14): Windows command lines against Node, with a real executable.
//!
//! The stub `gamelib-launch-cmdline-echo` prints the command line Windows started it with (`GetCommandLineW()`) and
//! its own parse of it. For each row of an argv table the test starts the stub three ways: through the Rust helper
//! spawn path (`SpecProcRunner`), through the game spawn path (`spawn_game_tracked`) and through Node's
//! `child_process.spawnSync`, and checks what each produced.
//!
//! What is asserted, and why it is not "the three command lines are byte-equal":
//!
//! 1. **The child's argv equals the argv sent, on all three paths, for every row.** This is the property that
//!    matters (T-88.2-20, argument injection): whatever a runner argument holds, the program receives exactly it.
//! 2. **The helper and the game path build the same command line**, byte for byte: both are Rust's `std` quoting.
//! 3. **Rust and Node build the same command line** (the part after the program name) for every row with no `"`
//!    in it. The program name is left out: Rust always wraps it in quotes, libuv only when it needs them, so
//!    `"C:\x\echo.exe" a` and `C:\x\echo.exe a` are one command line to every program. For a row WITH a `"`
//!    the two quote differently by design (libuv wraps the whole argument in quotes and escapes inside, Rust
//!    escapes in place: `"a\"b"` against `a\"b`); the CRT parses both to the same argument, which is what (1)
//!    asserts. Those rows are printed with both command lines, so a reviewer sees the difference, and are not
//!    compared byte for byte. The difference is recorded in the D-20 todo for the Windows runtime differences.
//!
//! Batch files (`.bat`, `.cmd`, assumption A4): Node 18.20.2 and later refuses to start one without a shell
//! (`spawn EINVAL`), Rust's std runs it through cmd.exe. The same table is run against `echo.bat` and `echo.cmd`;
//! the test records, per row, what Node did and what Rust's std did, asserts that Node refuses every row (the
//! refusal depends on the file's extension, not its arguments), and that `call_runner`'s direct path refuses a
//! `.bat` or `.cmd` with exactly the message Node threw, so the outcome of a call is the same on both runtimes.
//!
//! The PowerShell form (quick 261129-21p): `the_powershell_form_hands_the_runner_every_part_verbatim` runs
//! `call_runner` on a Windows context with the real powershell.exe on PATH and asserts that a `$name`, `${..}`,
//! a `$(..)` (which must not run), a backtick, a single quote and a smart quote reach the runner unchanged. Quick
//! 261129-adq: `the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact` does the same for
//! backslashes and double quotes, now that each argument is Windows-quoted (the delta
//! `powershell-windows-quoted-arguments`).
//!
//! No vacuous skip: when `GITHUB_ACTIONS` is set and `node` (or powershell.exe) is missing the test fails; off CI
//! it says why and skips. Every child runs with the fake profile's eight variables set (never the operator's profile, D-22).
#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use common::{runtime, Rig};
use gamelib_core::process::{Pipe, ProcSpec, SpecRunner};
use gamelib_engine::ctx::Platform;
use gamelib_engine::testing::RecordingLog;
use gamelib_launch::runner::call_runner::{
    call_runner, powershell_command, ExecResult, RunnerCallArgs, RunnerHost, BATCH_REFUSAL,
};
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_proc::{spawn_game_tracked, SpecProcRunner};
use serde_json::{json, Value};

const ECHO: &str = env!("CARGO_BIN_EXE_gamelib-launch-cmdline-echo");
const STUB_GAME: &str = env!("CARGO_BIN_EXE_gamelib-launch-stub-game");

/// Run on Node: every row through `spawnSync` against the echo stub, and every row against each batch file, then
/// the message `spawn` throws for a batch file (the TS runner's call: it throws inside a promise executor).
const NODE_SCRIPT: &str = r#"'use strict'
const { spawnSync, spawn } = require('node:child_process')
const fs = require('node:fs')
const input = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'))
const sync = (file, args) => {
  const r = spawnSync(file, args, { encoding: 'utf8' })
  return { status: r.status, stdout: r.stdout, error: r.error ? r.error.code : null }
}
const refusal = (file, cwd) =>
  new Promise((resolve) => {
    try {
      const child = spawn(file, ['x'], { cwd, stdio: 'ignore' })
      child.once('error', (e) => resolve(e.message))
      child.once('close', () => resolve(null))
    } catch (e) {
      resolve(e.message)
    }
  })
async function main() {
  const out = { node: process.version, exe: [], batch: {} }
  for (const row of input.rows) out.exe.push({ name: row.name, ...sync(input.exe, row.args) })
  for (const target of input.batch) {
    out.batch[target.name] = {
      rows: input.rows.map((row) => ({ name: row.name, ...sync(target.path, row.args) })),
      message: await refusal(target.name, input.dir)
    }
  }
  process.stdout.write(JSON.stringify(out))
}
main()
"#;

struct Row {
    name: &'static str,
    args: Vec<String>,
}

impl Row {
    fn new(name: &'static str, args: &[&str]) -> Row {
        Row {
            name,
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn has_quote(&self) -> bool {
        self.args.iter().any(|a| a.contains('"'))
    }
}

/// The argv table: every shape the plan names, then the PowerShell `-ArgumentList` strings `callRunner` builds.
fn rows() -> Vec<Row> {
    let parts = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let mut rows = vec![
        Row::new("plain", &["alpha", "beta", "--flag=1"]),
        Row::new(
            "spaces",
            &["two words", "C:\\Program Files\\GameLib\\x.exe"],
        ),
        Row::new("embedded-quotes", &["say \"hi\"", "a\"b", "\"", "\"\""]),
        Row::new("trailing-backslash", &["C:\\dir\\", "C:\\my dir\\", "\\"]),
        Row::new(
            "backslashes-before-quote",
            &["a\\\"b", "a\\\\\"b", "\\\\\\\"", "x y\\\"z", "x y\\\\"],
        ),
        Row::new("empty-argument", &["", "after", ""]),
        Row::new("tab", &["a\tb", "\t", "x\ty z"]),
        Row::new(
            "non-ascii",
            &["caf\u{e9} \u{fc}n\u{ef}", "ゲーム", "日本 語"],
        ),
        Row::new("percent-path", &["%PATH%", "%USERPROFILE%\\x", "100%"]),
        Row::new("shell-metacharacters", &["^&|<>", "a&b", "a|b c", "(x)"]),
        Row::new("single-quote-and-backtick", &["it's", "`x`", "$env:PATH"]),
        Row::new("flags", &["--flag=value with space", "-k", "/c", "--"]),
        Row::new("long-argument", &[&"x".repeat(3000), &"y z ".repeat(200)]),
    ];
    // What callRunner hands powershell for a runner path and parts with spaces, quotes and backslashes.
    let hostile = powershell_command(
        "C:\\Program Files\\Legendary\\legendary.exe",
        &parts(&[
            "launch",
            "Game App",
            "--token",
            "a\"b",
            "C:\\path with space\\",
            "",
        ]),
    );
    rows.push(Row {
        name: "powershell-wrapper-hostile",
        args: hostile,
    });
    let plain = powershell_command("C:\\tools\\gogdl.exe", &parts(&["info", "1234"]));
    rows.push(Row {
        name: "powershell-wrapper-plain",
        args: plain,
    });
    let none = powershell_command("C:\\tools\\nile.exe", &[]);
    rows.push(Row {
        name: "powershell-wrapper-no-arguments",
        args: none,
    });
    rows
}

struct Echo {
    command_line: String,
    argv: Vec<String>,
}

fn parse_echo(text: &str) -> Echo {
    let mut lines = text.lines();
    let command_line = lines.next().expect("a command line").to_string();
    let argv = serde_json::from_str(lines.next().expect("an argv line")).expect("argv json");
    Echo { command_line, argv }
}

/// The command line after its program token (CreateProcess's rule: a leading quote ends at the next quote,
/// otherwise the token ends at the first space or tab).
fn args_part(command_line: &str) -> &str {
    let rest = match command_line.strip_prefix('"') {
        Some(after) => after.find('"').map_or("", |i| &after[i + 1..]),
        None => command_line
            .find([' ', '\t'])
            .map_or("", |i| &command_line[i..]),
    };
    rest.trim_start_matches([' ', '\t'])
}

fn env_pairs(rig: &Rig) -> Vec<(String, String)> {
    rig.home
        .env()
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string_lossy().into_owned()))
        .collect()
}

fn via_helper(rig: &Rig, args: &[String]) -> Echo {
    let mut spec = ProcSpec::new("cmdline-echo", ECHO);
    spec.argv = args.to_vec();
    spec.env = env_pairs(rig);
    let out = runtime().block_on(SpecProcRunner.run(spec, None));
    assert_eq!(out.code, Some(0), "{out:?}");
    parse_echo(&out.stdout)
}

fn via_game(rig: &Rig, args: &[String], tag: usize) -> Echo {
    let capture = rig.root().join(format!("game-{tag}.out"));
    let mut cmd = Command::new(ECHO);
    cmd.args(args);
    rig.home.apply(&mut cmd);
    let mut handle = spawn_game_tracked(cmd, Some(&capture)).expect("the game spawn");
    handle.wait_leader_exit().expect("the leader exits");
    let status = handle.reap_status().expect("the leader's status");
    assert!(status.success(), "{status:?}");
    parse_echo(&std::fs::read_to_string(&capture).expect("the capture file"))
}

/// Whether Node is there; on CI a missing Node is a failure, off CI a printed skip.
fn node_available() -> bool {
    let ok = Command::new("node")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !ok {
        if std::env::var("GITHUB_ACTIONS").is_ok() {
            panic!("node is required on CI for the Windows quoting cross-check but `node --version` failed");
        }
        println!("SKIP windows_quoting: node is not installed");
    }
    ok
}

/// Writes the batch echo scripts and the Node script, runs Node once and answers its JSON.
fn run_node(rig: &Rig, rows: &[Row]) -> (Value, std::path::PathBuf) {
    let dir = rig.root().join("batch");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["echo.bat", "echo.cmd"] {
        std::fs::write(dir.join(name), "@echo %*\r\n").unwrap();
    }
    let script = rig.root().join("crosscheck.js");
    std::fs::write(&script, NODE_SCRIPT).unwrap();
    let input = rig.root().join("rows.json");
    let table: Vec<Value> = rows
        .iter()
        .map(|row| json!({ "name": row.name, "args": row.args }))
        .collect();
    let batch: Vec<Value> = ["echo.bat", "echo.cmd"]
        .iter()
        .map(|name| json!({ "name": name, "path": dir.join(name).to_string_lossy() }))
        .collect();
    std::fs::write(
        &input,
        json!({ "exe": ECHO, "rows": table, "batch": batch, "dir": dir.to_string_lossy() })
            .to_string(),
    )
    .unwrap();
    let mut cmd = Command::new("node");
    cmd.arg(&script).arg(&input).stdin(Stdio::null());
    rig.home.apply(&mut cmd);
    let out = cmd.output().expect("node runs");
    assert!(
        out.status.success(),
        "node failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("node prints UTF-8");
    (serde_json::from_str(&text).expect("node prints JSON"), dir)
}

#[test]
fn rust_and_node_hand_the_child_the_same_arguments_for_every_exe_row() {
    if !node_available() {
        return;
    }
    let rig = Rig::new();
    let rows = rows();
    assert!(rows.len() >= 12, "the table holds {} rows", rows.len());
    let (node, _dir) = run_node(&rig, &rows);
    println!("node {}", node["node"]);

    let mut failures: Vec<String> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let helper = via_helper(&rig, &row.args);
        let game = via_game(&rig, &row.args, index);
        let theirs = &node["exe"][index];
        if theirs["error"] != Value::Null || theirs["status"] != json!(0) {
            failures.push(format!(
                "{}: node could not run the stub: {theirs}",
                row.name
            ));
            continue;
        }
        let node_echo = parse_echo(theirs["stdout"].as_str().unwrap_or_default());

        // (1) The child receives exactly the arguments sent, on every path.
        for (path, echo) in [("helper", &helper), ("game", &game), ("node", &node_echo)] {
            if echo.argv != row.args {
                failures.push(format!(
                    "{}: the {path} path handed the child {:?}, want {:?} (command line {:?})",
                    row.name, echo.argv, row.args, echo.command_line
                ));
            }
        }
        // (2) The two Rust paths build one command line.
        if args_part(&helper.command_line) != args_part(&game.command_line) {
            failures.push(format!(
                "{}: helper {:?} and game {:?} command lines differ",
                row.name, helper.command_line, game.command_line
            ));
        }
        // (3) Rust and Node agree byte for byte where no quote is involved; otherwise print both.
        let (rust, theirs_line) = (
            args_part(&helper.command_line),
            args_part(&node_echo.command_line),
        );
        if row.has_quote() {
            println!(
                "{}: rust {rust:?} | node {theirs_line:?}{}",
                row.name,
                if rust == theirs_line {
                    " (equal)"
                } else {
                    " (differ: both parse to the same argv)"
                }
            );
        } else if rust != theirs_line {
            failures.push(format!(
                "{}: rust built {rust:?}, node built {theirs_line:?}",
                row.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn windows_call(bin: &str, dir: &Path, class: &str) -> RunnerCallArgs {
    serde_json::from_value(json!({
        "commandParts": ["x"],
        "runner": {
            "name": "sideload",
            "bin": bin,
            "dir": dir.to_string_lossy(),
            "logPrefix": "Sideload",
        },
        "abortId": "windows-quoting",
        "spawnClass": class,
        "skipErrorHandler": true,
    }))
    .expect("a call")
}

#[test]
fn batch_files_are_refused_by_node_and_by_the_direct_runner_path_with_one_message() {
    if !node_available() {
        return;
    }
    let rig = Rig::new();
    let rows = rows();
    let (node, dir) = run_node(&rig, &rows);

    for name in ["echo.bat", "echo.cmd"] {
        let target = &node["batch"][name];
        let path = dir.join(name);
        // The record, per row: what Node did, and what Rust's std does with the same file and arguments.
        let mut refused = 0;
        for (index, row) in rows.iter().enumerate() {
            let theirs = &target["rows"][index];
            let rust = Command::new(&path)
                .args(&row.args)
                .stdin(Stdio::null())
                .output()
                .map(|out| format!("ran, status {:?}", out.status.code()))
                .unwrap_or_else(|e| format!("refused ({:?}: {e})", e.kind()));
            println!(
                "{name} {}: node {} | rust std {rust}",
                row.name,
                if theirs["error"] == json!("EINVAL") {
                    "refused (EINVAL)".to_string()
                } else {
                    format!("ran, status {}", theirs["status"])
                }
            );
            if theirs["error"] == json!("EINVAL") {
                refused += 1;
            }
        }
        assert_eq!(
            refused,
            rows.len(),
            "{name}: node refuses by extension, so it must refuse every row (it refused {refused} of {})",
            rows.len()
        );

        // The message Node threw, and the Rust direct path's answer to the same call.
        let message = target["message"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: node threw no message for a batch file"));
        assert_eq!(
            message, BATCH_REFUSAL,
            "node's text is the one the runner copies"
        );
        for class in ["helper", "game"] {
            let ctx = rig.launch_ctx(
                Platform::Windows,
                Arc::new(SpecProcRunner),
                Arc::new(RecordingLog::new()),
            );
            let host = RunnerHost {
                env: rig.pinned_env(),
                path: String::new(),
            };
            let result = runtime().block_on(call_runner(
                &ctx,
                windows_call(name, &dir, class),
                &host,
                Arc::new(NullSink),
            ));
            assert_eq!(result.error.as_deref(), Some(message), "{name} {class}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The PowerShell form, end to end (quick 261129-21p)
// ---------------------------------------------------------------------------------------------

/// Keeps every raw stdout chunk: the result's `stdout` is built from trimmed chunks, so two writes can lose the
/// newline `parse_echo` needs.
struct Collect(Mutex<String>);

impl OutputSink for Collect {
    fn chunk(&self, pipe: Pipe, text: &str) {
        if pipe == Pipe::Stdout {
            self.0.lock().unwrap().push_str(text);
        }
    }
}

/// `SystemRoot` and the directory holding the real `powershell.exe`, or `None` (a panic on CI, a printed skip
/// elsewhere).
fn powershell_dir() -> Option<(String, String)> {
    let system_root = std::env::var("SystemRoot").unwrap_or_default();
    let dir = format!("{system_root}\\System32\\WindowsPowerShell\\v1.0");
    if !system_root.is_empty() && Path::new(&dir).join("powershell.exe").is_file() {
        return Some((system_root, dir));
    }
    if std::env::var("GITHUB_ACTIONS").is_ok() {
        panic!(
            "powershell.exe is required on CI for the PowerShell quoting test but {dir} has none"
        );
    }
    println!("SKIP windows_quoting: powershell.exe is not installed");
    None
}

/// One `call_runner` through the real powershell.exe over the echo stub at `stub`: the call's error, the stub's
/// echo (when it printed one) and the command line the call logged.
fn powershell_call(
    rig: &Rig,
    stub: &Path,
    parts: &[String],
    system_root: &str,
    powershell_dir: &str,
) -> (Option<String>, Option<Echo>, String) {
    let sink = Arc::new(Collect(Mutex::new(String::new())));
    let result = powershell_run(
        rig,
        "sideload",
        stub,
        parts,
        system_root,
        powershell_dir,
        sink.clone(),
    );
    let text = sink.0.lock().unwrap().clone();
    let echo = text
        .lines()
        .nth(1)
        .and_then(|line| serde_json::from_str::<Vec<String>>(line).ok())
        .map(|argv| Echo {
            command_line: text.lines().next().unwrap_or_default().to_string(),
            argv,
        });
    (result.error, echo, result.full_command)
}

/// One helper run of the program at `stub`, as `runner`'s, with the real powershell.exe on `PATH`. A sideload run goes
/// through it; a store's run of an absolute `.exe` does not.
fn powershell_run(
    rig: &Rig,
    runner: &str,
    stub: &Path,
    parts: &[String],
    system_root: &str,
    powershell_dir: &str,
    sink: Arc<dyn OutputSink>,
) -> ExecResult {
    let path = format!("{powershell_dir};{system_root}\\System32");
    let mut env = rig.pinned_env();
    env.insert("PATH".to_string(), path.clone());
    // powershell.exe will not start without these (measured); neither is a profile variable (D-22).
    env.insert("SystemRoot".to_string(), system_root.to_string());
    env.insert("windir".to_string(), system_root.to_string());
    // A fresh ctx per call: the PowerShell probe is cached per ctx.
    let ctx = rig.launch_ctx(
        Platform::Windows,
        Arc::new(SpecProcRunner),
        Arc::new(RecordingLog::new()),
    );
    let host = RunnerHost { env, path };
    let args: RunnerCallArgs = serde_json::from_value(json!({
        "commandParts": parts,
        "runner": {
            "name": runner,
            "bin": stub.file_name().unwrap().to_string_lossy(),
            "dir": stub.parent().unwrap().to_string_lossy(),
            "logPrefix": "Sideload",
        },
        "abortId": "windows-quoting-powershell",
        "spawnClass": "helper",
        "skipErrorHandler": true,
    }))
    .expect("a call");
    runtime().block_on(call_runner(&ctx, args, &host, sink))
}

#[test]
fn the_powershell_form_hands_the_runner_every_part_verbatim() {
    let Some((system_root, powershell_dir)) = powershell_dir() else {
        return;
    };
    let rig = Rig::new();
    let stub: PathBuf = rig.tools().join("echo.exe");
    std::fs::create_dir_all(stub.parent().unwrap()).unwrap();
    std::fs::copy(ECHO, &stub).unwrap();
    let quirky_dir = rig.root().join("bin $HOME 'q'");
    std::fs::create_dir_all(&quirky_dir).unwrap();
    let quirky_stub = quirky_dir.join("echo.exe");
    std::fs::copy(ECHO, &quirky_stub).unwrap();

    // Forward slashes, so the part that names the sentinel holds no backslash.
    let sentinel = format!("{}/pwned", rig.root().to_string_lossy().replace('\\', "/"));
    // No part here holds a backslash or a double quote: those two have their own test,
    // `the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact` (quick 261129-adq).
    let hostile: Vec<String> = [
        "pa$$word",
        "$HOME",
        "$env:PATH",
        "${env:USERNAME}",
        &format!("$(Set-Content -LiteralPath '{sentinel}' -Value x)"),
        "a`tb",
        "`$x",
        "it's",
        "\u{2018}left\u{2019} and \u{201a}base\u{201b}",
        "two words",
        "100%",
        "a;b|c&d",
        "--password=$ecret",
    ]
    .iter()
    .map(|part| part.to_string())
    .collect();

    let (error, echo, full_command) =
        powershell_call(&rig, &stub, &hostile, &system_root, &powershell_dir);
    println!("full command: {full_command}");
    if let Some(echo) = &echo {
        println!("command line: {}", echo.command_line);
    }
    assert!(
        !Path::new(&sentinel).exists(),
        "a $(...) in a part ran as PowerShell: {sentinel} was written"
    );
    assert_eq!(error, None, "the call failed");
    let echo = echo.expect("the stub printed its argv");
    assert_eq!(echo.argv, hostile, "the runner's argv");

    // A runner directory holding `$`, a space and `'` starts.
    let (error, echo, _) = powershell_call(
        &rig,
        &quirky_stub,
        &["x".to_string()],
        &system_root,
        &powershell_dir,
    );
    assert_eq!(error, None, "the runner in bin $HOME 'q' did not start");
    assert_eq!(echo.expect("the stub printed its argv").argv, ["x"]);
}

#[test]
fn the_powershell_form_hands_the_runner_backslashes_and_double_quotes_intact() {
    let Some((system_root, powershell_dir)) = powershell_dir() else {
        return;
    };
    let rig = Rig::new();
    let stub: PathBuf = rig.tools().join("echo.exe");
    std::fs::create_dir_all(stub.parent().unwrap()).unwrap();
    std::fs::copy(ECHO, &stub).unwrap();

    // No empty part: call_runner drops empty arguments. `a"b` then `c` is the pair that used to merge into one.
    let parts: Vec<String> = [
        r#"C:\dir\x"#,
        r#"C:\my dir\"#,
        r#"\\server\share\"#,
        r#"\"#,
        r#"a"b"#,
        r#"c"#,
        r#"say "hi""#,
        r#"a\"b"#,
        r#"x y\\"#,
        r#"""#,
        r#"--password=a\"b"#,
        r#"pa$$"word'\"#,
    ]
    .iter()
    .map(|part| part.to_string())
    .collect();

    let (error, echo, full_command) =
        powershell_call(&rig, &stub, &parts, &system_root, &powershell_dir);
    println!("full command: {full_command}");
    if let Some(echo) = &echo {
        println!("command line: {}", echo.command_line);
        println!("argv: {:?}", echo.argv);
    }
    assert_eq!(error, None, "the call failed");
    let echo = echo.expect("the stub printed its argv");
    assert_eq!(echo.argv, parts, "the runner's argv");
}

/// A helper's exit code comes through PowerShell, whose `Start-Process -Wait` alone ends with 0 (2026-12-29).
#[test]
fn the_powershell_form_passes_a_helpers_exit_code_on() {
    let Some((system_root, powershell_dir)) = powershell_dir() else {
        return;
    };
    let rig = Rig::new();
    let run = |program: &Path, code: &str| {
        let parts = ["exit", "--code", code].map(str::to_string);
        let sink = Arc::new(NullSink);
        powershell_run(
            &rig,
            "sideload",
            program,
            &parts,
            &system_root,
            &powershell_dir,
            sink,
        )
    };
    // The last one is 0xC0000005, an access violation: how a crashed program ends.
    for (code, error) in [
        ("0", None),
        ("3", Some("Process exited with code 3")),
        ("3221225477", Some("Process exited with code -1073741819")),
    ] {
        let result = run(Path::new(STUB_GAME), code);
        assert_eq!(result.error.as_deref(), error);
        assert_eq!(result.abort, None);
    }
    let missing = run(&rig.root().join("no-such-helper.exe"), "0");
    assert_eq!(missing.error.as_deref(), Some("Process exited with code 1"));
}

/// A store helper is started itself although powershell.exe is on `PATH` (todo 2026-12-29: `Start-Process -Wait` added
/// about a second to every run). Its exit code, its arguments and a failed start are its own. Each code is run several
/// times: a helper that ends at once is what broke the `WaitForExit()` form (2026-12-30).
#[test]
fn a_store_helper_runs_without_powershell() {
    let Some((system_root, powershell_dir)) = powershell_dir() else {
        return;
    };
    let rig = Rig::new();
    let run = |runner: &str, program: &Path, parts: &[String], sink: Arc<dyn OutputSink>| {
        powershell_run(
            &rig,
            runner,
            program,
            parts,
            &system_root,
            &powershell_dir,
            sink,
        )
    };
    for runner in ["legendary", "gog", "nile"] {
        for (code, error) in [
            ("0", None),
            ("3", Some("Process exited with code 3")),
            ("3221225477", Some("Process exited with code -1073741819")),
        ] {
            let parts = ["exit", "--code", code].map(str::to_string);
            for _ in 0..5 {
                let result = run(runner, Path::new(STUB_GAME), &parts, Arc::new(NullSink));
                assert_eq!(result.error.as_deref(), error, "{runner} {code}");
                assert!(
                    !result.full_command.contains("Start-Process"),
                    "{}",
                    result.full_command
                );
            }
        }
    }

    let parts: Vec<String> = [r#"C:\my dir\"#, r#"a"b"#, "$HOME", "it's", "two words"]
        .map(str::to_string)
        .to_vec();
    let sink = Arc::new(Collect(Mutex::new(String::new())));
    let result = run("gog", Path::new(ECHO), &parts, sink.clone());
    assert_eq!(result.error, None);
    let text = sink.0.lock().unwrap().clone();
    let argv: Vec<String> =
        serde_json::from_str(text.lines().nth(1).expect("the stub printed its argv")).unwrap();
    assert_eq!(argv, parts, "the helper's argv");

    let missing = rig.root().join("no-such-helper.exe");
    let missing = run("nile", &missing, &parts, Arc::new(NullSink));
    let error = missing.error.expect("a missing program is an error");
    println!("missing program: {error}");
    assert!(!error.starts_with("Process exited"), "{error}");

    // `legendary uninstall` runs the game's own uninstaller, which `-Wait` also waits for.
    let parts = ["uninstall", "App"].map(str::to_string);
    let uninstall = run("legendary", Path::new(ECHO), &parts, Arc::new(NullSink));
    assert!(uninstall.full_command.contains("Start-Process"));
}
