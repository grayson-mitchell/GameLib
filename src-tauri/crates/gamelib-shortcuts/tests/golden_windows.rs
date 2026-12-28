//! Replays the Windows goldens recorded from the TypeScript (94-07) through the Rust port (94-16):
//! `golden/windows` over `writeWindowsShortcut` (`env-`), over the PowerShell spawns of `addShortcuts`
//! (`lnk-`) and over `readWindowsShellFolder` (`reg-`, also replayed by `golden_paths`). A golden is the
//! TS's answer, never a value typed here.
//!
//! The spawn goldens are exact: program, argv, the CRLF stdin bytes, the environment, the timeout, the
//! hidden window, and the outcome. Every spawn goes through a recording `SpecRunner` that creates or omits
//! the `.lnk` per the case; nothing starts PowerShell, and nothing is written outside a fresh `FakeHome`.
//! The two real runs (Windows only) write a `.lnk` into a temp profile and read its bytes: one holds the launch
//! URL as its arguments, the other seeds the Electron-era form and re-adds over it (quick 261203-7fz).
//! They get a wider bound than the app (`REAL_POWERSHELL_BOUND`); the goldens pin the shipped one.
//!
//! `deltas.json` (quick 261128-810) is not a case, and `golden_paths` replays its REG_SZ arm. Nor is
//! `stem-deltas.json` (quick 261129-cn1), which `golden_add` replays: this file writes to a fixed `a.lnk`.
//!
//! Every slice has a floor: a manifest count the directory does not match, a family nobody replays, or a
//! count under the floor fails the test instead of letting an empty or truncated case set pass.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use gamelib_core::process::{BoxFuture, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_shortcuts::launch_url::launch_url;
use gamelib_shortcuts::registry::{read_windows_shell_folder, WindowsShellFolder};
use gamelib_shortcuts::testing::{RecordedSpawn, ScriptedRunner};
use gamelib_shortcuts::windows::icon::{
    resolve_windows_shortcut_icon, resolve_with, DirItem, EntryKind, IconFs, IconGame, IconSource,
    RealFs,
};
use gamelib_shortcuts::windows::lnk::{
    write_windows_shortcut, ShortcutDetails, POWERSHELL_ARGS, WRITE_SHORTCUT_SCRIPT,
    WRITE_SHORTCUT_TIMEOUT,
};
use gamelib_testutil::FakeHome;
use serde_json::Value;

fn golden_dir(slice: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join(slice)
}

struct Cases {
    manifest_count: usize,
    manifest_floor: usize,
    cases: BTreeMap<String, Value>,
}

fn load(slice: &str) -> Cases {
    let dir = golden_dir(slice);
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(dir.join("MANIFEST.json")).expect("a slice has a MANIFEST.json"),
    )
    .expect("MANIFEST.json is JSON");
    let count = |key: &str| {
        manifest[key]
            .as_u64()
            .unwrap_or_else(|| panic!("{slice}: manifest has no {key}")) as usize
    };
    let mut cases = BTreeMap::new();
    for entry in fs::read_dir(&dir).expect("the slice directory exists") {
        let path = entry.expect("a directory entry").path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !name.ends_with(".json")
            || name == "MANIFEST.json"
            || name == "deltas.json"
            || name == "stem-deltas.json"
        {
            continue;
        }
        let text = fs::read_to_string(&path).expect("a golden is readable");
        let value: Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{slice}/{name}: not JSON: {e}"));
        cases.insert(name.trim_end_matches(".json").to_string(), value);
    }
    Cases {
        manifest_count: count("count"),
        manifest_floor: count("floor"),
        cases,
    }
}

impl Cases {
    /// The anti-vacuity gate: the directory matches its manifest and clears its floor.
    fn assert_floor(&self, slice: &str) {
        assert_eq!(
            self.cases.len(),
            self.manifest_count,
            "{slice}: the directory holds {} goldens, the manifest says {}",
            self.cases.len(),
            self.manifest_count
        );
        assert!(
            self.cases.len() >= self.manifest_floor,
            "{slice}: {} goldens is under the floor {}",
            self.cases.len(),
            self.manifest_floor
        );
    }

    fn family(&self, family: &str) -> Vec<(&String, &Value)> {
        self.cases
            .iter()
            .filter(|(_, case)| case["family"].as_str() == Some(family))
            .collect()
    }
}

// ----------------------------------------------------------------------------------- the runner

/// A `SpecRunner` that records every spawn, answers `answer`, and, like a PowerShell that succeeded, writes
/// the `.lnk` named by `GAMELIB_LNK_PATH` when it exited 0 and the case says the file is there.
struct LnkRunner {
    answer: SpecOutput,
    create_lnk: bool,
    spawns: Mutex<Vec<RecordedSpawn>>,
}

impl LnkRunner {
    fn new(answer: SpecOutput, create_lnk: bool) -> LnkRunner {
        LnkRunner {
            answer,
            create_lnk,
            spawns: Mutex::new(Vec::new()),
        }
    }

    fn spawns(&self) -> Vec<RecordedSpawn> {
        self.spawns.lock().expect("the spawn log").clone()
    }
}

impl SpecRunner for LnkRunner {
    fn run(&self, spec: ProcSpec, _on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        if self.create_lnk && self.answer.code == Some(0) {
            let path = spec
                .env
                .iter()
                .find(|(k, _)| k == "GAMELIB_LNK_PATH")
                .map(|(_, v)| PathBuf::from(v))
                .expect("the spawn carries GAMELIB_LNK_PATH");
            fs::create_dir_all(path.parent().expect("a parent")).expect("lnk parent");
            fs::write(&path, b"L").expect("the scripted .lnk");
        }
        self.spawns
            .lock()
            .expect("the spawn log")
            .push(RecordedSpawn {
                label: spec.label,
                program: spec.program,
                argv: spec.argv,
                env: spec.env,
                replace_env: spec.replace_env,
                cwd: spec.cwd,
                stdin: spec.stdin,
                timeout: spec.timeout,
                hide_window: spec.hide_window,
            });
        let answer = self.answer.clone();
        Box::pin(async move { answer })
    }
}

/// The scripted `powershell.exe` / `reg.exe` answer a golden recorded: `{code, stdout?, stderr?, timedOut?,
/// throws?}`.
fn scripted_output(scripted: &Value) -> SpecOutput {
    if let Some(throws) = scripted["throws"].as_str() {
        // A spawn that could not start: no exit code, the reason in stderr (the SpecRunner contract).
        return SpecOutput {
            code: None,
            stderr: throws.to_string(),
            ..SpecOutput::default()
        };
    }
    SpecOutput {
        code: scripted["code"].as_i64().map(|c| c as i32),
        stdout: scripted["stdout"].as_str().unwrap_or_default().to_string(),
        stderr: scripted["stderr"].as_str().unwrap_or_default().to_string(),
        timed_out: scripted["timedOut"].as_bool().unwrap_or(false),
        ..SpecOutput::default()
    }
}

/// The environment the shell hands the writer: what the oracle's process had besides the `GAMELIB_LNK_*`
/// names. The golden's `envDiff` is recorded against it (`inheritsProcessEnv: true`).
fn base_env() -> Vec<(String, String)> {
    vec![
        ("PATH".to_string(), "C:\\Oracle\\bin".to_string()),
        ("TEMP".to_string(), "C:\\Oracle\\tmp".to_string()),
    ]
}

/// A spawn golden's string array.
fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("an array")
        .iter()
        .map(|v| v.as_str().expect("a string").to_string())
        .collect()
}

/// Checks one recorded PowerShell spawn against the golden's: everything but the `.lnk` path (which the
/// replay puts in a temp folder; `real_lnk` stands in for the golden's `GAMELIB_LNK_PATH`).
fn spawn_mismatch(seen: &RecordedSpawn, golden: &Value, real_lnk: &Path) -> Option<String> {
    let mut want_env: BTreeMap<String, String> = base_env().into_iter().collect();
    for (name, value) in golden["envDiff"]["set"].as_object().expect("envDiff.set") {
        want_env.insert(name.clone(), value.as_str().expect("env value").to_string());
    }
    want_env.insert(
        "GAMELIB_LNK_PATH".to_string(),
        real_lnk.to_string_lossy().into_owned(),
    );
    let got_env: BTreeMap<String, String> = seen.env.iter().cloned().collect();
    let timeout = golden["options"]["timeoutMs"]
        .as_u64()
        .map(Duration::from_millis);
    let mut problems = Vec::new();
    if seen.label != "shortcuts-lnk" {
        problems.push(format!("label {}", seen.label));
    }
    if seen.program != golden["program"].as_str().unwrap_or_default() {
        problems.push(format!("program {}", seen.program));
    }
    if seen.argv != strings(&golden["argv"]) {
        problems.push(format!("argv {:?}", seen.argv));
    }
    if seen.stdin.as_deref() != golden["stdin"].as_str() {
        problems.push("stdin differs from the recorded script".to_string());
    }
    if got_env != want_env || seen.env.len() != got_env.len() {
        problems.push(format!("env {got_env:?} want {want_env:?}"));
    }
    if !golden["envDiff"]["unset"]
        .as_array()
        .is_some_and(Vec::is_empty)
    {
        problems.push("the golden unsets a variable".to_string());
    }
    if seen.timeout != timeout {
        problems.push(format!("timeout {:?} want {timeout:?}", seen.timeout));
    }
    if seen.hide_window != golden["options"]["windowsHide"].as_bool().unwrap_or(false) {
        problems.push(format!("hide_window {}", seen.hide_window));
    }
    if seen.replace_env != golden["options"]["replaceEnv"].as_bool().unwrap_or(false) {
        problems.push(format!("replace_env {}", seen.replace_env));
    }
    if golden["options"]["inheritsProcessEnv"].as_bool() != Some(true) {
        problems.push("the golden does not inherit the process env".to_string());
    }
    if seen.cwd.is_some() || !golden["cwd"].is_null() {
        problems.push("a cwd".to_string());
    }
    if problems.is_empty() {
        None
    } else {
        Some(problems.join("; "))
    }
}

fn details_of(value: &Value) -> ShortcutDetails {
    ShortcutDetails {
        target: value["target"].as_str().expect("a target").to_string(),
        args: value["args"].as_str().map(str::to_string),
        icon: value["icon"].as_str().map(str::to_string),
        icon_index: value["iconIndex"].as_i64().map(|i| i as i32),
    }
}

// ------------------------------------------------------------------------------------ the tests

#[tokio::test]
async fn the_writer_replays_every_env_golden() {
    let slice = load("windows");
    slice.assert_floor("windows");
    let cases = slice.family("env");
    assert!(cases.len() >= 10, "only {} env goldens", cases.len());
    let mut failures = Vec::new();
    for (id, case) in &cases {
        let home = FakeHome::new("gamelib-lnk-env-");
        let lnk = home.root().join("Desktop").join("Game.lnk");
        let input = &case["input"];
        let system_root = input["systemRoot"].as_str().map(PathBuf::from);
        let details = details_of(&input["details"]);
        let runner = LnkRunner::new(
            SpecOutput {
                code: Some(0),
                ..SpecOutput::default()
            },
            input["lnkPresentAfterExit0"].as_bool() == Some(true),
        );
        let got =
            write_windows_shortcut(&runner, &base_env(), system_root.as_deref(), &lnk, &details)
                .await
                .map_err(|e| e.to_string());
        let want: Result<(), String> = if case["outcome"]["ok"].as_bool() == Some(true) {
            Ok(())
        } else {
            Err(case["outcome"]["error"]
                .as_str()
                .expect("an error")
                .to_string())
        };
        if got != want {
            failures.push(format!("{id}: outcome {got:?} want {want:?}"));
        }
        let spawns = runner.spawns();
        let golden_spawns = case["spawns"].as_array().expect("spawns");
        if spawns.len() != 1 || golden_spawns.len() != 1 {
            failures.push(format!("{id}: {} spawns", spawns.len()));
            continue;
        }
        if let Some(problem) = spawn_mismatch(&spawns[0], &golden_spawns[0], &lnk) {
            failures.push(format!("{id}: {problem}"));
        }
    }
    println!("env goldens replayed: {}", cases.len());
    assert!(
        failures.is_empty(),
        "env mismatches:\n{}",
        failures.join("\n")
    );
}

/// The part of `addShortcuts` that is this plan's: every PowerShell spawn of a `lnk-` golden. The `.lnk`
/// path, the icon and the system root are the add flow's (94-18) and are taken from the golden; the target
/// URL is built here from the case's `appName` and `runner`, so the encoder, the quoting and the script are
/// held to what the TS spawned.
#[tokio::test]
async fn every_powershell_spawn_of_an_add_golden_replays() {
    let slice = load("windows");
    let cases = slice.family("lnk");
    assert!(cases.len() >= 30, "only {} lnk goldens", cases.len());
    let mut spawn_count = 0usize;
    let mut failures = Vec::new();
    for (id, case) in &cases {
        let input = &case["input"];
        let (Some(app_name), Some(runner_name)) =
            (input["appName"].as_str(), input["runner"].as_str())
        else {
            failures.push(format!("{id}: no appName or runner"));
            continue;
        };
        let message = case["outcome"]["message"].as_str().unwrap_or_default();
        for golden in case["spawns"]
            .as_array()
            .expect("spawns")
            .iter()
            .filter(|s| s["program"].as_str() == Some("powershell.exe"))
        {
            spawn_count += 1;
            let set = &golden["envDiff"]["set"];
            let golden_lnk = set["GAMELIB_LNK_PATH"].as_str().expect("a lnk path");
            let target = set["GAMELIB_LNK_TARGET"].as_str().expect("a target");
            let root = target
                .strip_suffix("\\explorer.exe")
                .expect("an explorer.exe target");
            let details = ShortcutDetails {
                target: launch_url(app_name, runner_name, true),
                args: None,
                icon: set["GAMELIB_LNK_ICON"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                icon_index: set["GAMELIB_LNK_ICON_INDEX"]
                    .as_str()
                    .and_then(|s| s.parse().ok()),
            };
            let home = FakeHome::new("gamelib-lnk-add-");
            let lnk = home.root().join("out").join("a.lnk");
            let answer = scripted_output(&input["powershell"]);
            let runner = LnkRunner::new(
                answer,
                input["lnkPresentAfterExit0"].as_bool() == Some(true),
            );
            let got =
                write_windows_shortcut(&runner, &base_env(), Some(Path::new(root)), &lnk, &details)
                    .await;
            let spawns = runner.spawns();
            if spawns.len() != 1 {
                failures.push(format!("{id}: {} spawns", spawns.len()));
                continue;
            }
            if let Some(problem) = spawn_mismatch(&spawns[0], golden, &lnk) {
                failures.push(format!("{id}: {problem}"));
            }
            // The outcome: a failure is reported as `<lnk path>: <error>` in the add outcome's message; a
            // success never appears there.
            match got {
                Ok(()) => {
                    if message.contains(&format!("{golden_lnk}: powershell")) {
                        failures.push(format!("{id}: ok, but the message blames {golden_lnk}"));
                    }
                }
                Err(error) => {
                    if !message.contains(&format!("{golden_lnk}: {error}")) {
                        failures.push(format!(
                            "{id}: error {error:?} is not in the recorded message {message:?}"
                        ));
                    }
                }
            }
        }
    }
    println!(
        "add goldens: {} cases, {spawn_count} PowerShell spawns replayed",
        cases.len()
    );
    assert!(
        spawn_count >= 60,
        "only {spawn_count} PowerShell spawns replayed"
    );
    assert!(
        failures.is_empty(),
        "lnk mismatches:\n{}",
        failures.join("\n")
    );
}

/// `reg-` is the Desktop folder query 94-11 ported; `golden_paths` pins its spawn. It is replayed here too
/// so this file accounts for every case in the windows manifest.
#[tokio::test]
async fn the_registry_goldens_resolve_to_the_recorded_folder() {
    let slice = load("windows");
    let cases = slice.family("reg");
    assert!(cases.len() >= 20, "only {} reg goldens", cases.len());
    let mut failures = Vec::new();
    for (id, case) in &cases {
        let folder = match case["input"]["name"].as_str() {
            Some("Desktop") => WindowsShellFolder::Desktop,
            Some("Personal") => WindowsShellFolder::Personal,
            other => panic!("{id}: an unknown value name {other:?}"),
        };
        let env: Vec<(String, String)> = case["input"]["env"]
            .as_object()
            .expect("env is an object")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().expect("env value").to_string()))
            .collect();
        let runner = ScriptedRunner::answering(scripted_output(&case["input"]["scripted"]));
        let got = read_windows_shell_folder(&runner, folder, &env).await;
        let want = case["folder"].as_str().map(PathBuf::from);
        if got != want {
            failures.push(format!("{id}: folder {got:?} want {want:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "reg mismatches:\n{}",
        failures.join("\n")
    );
}

/// Every golden in the slice belongs to a family a test replays: none is skipped by omission.
#[test]
fn every_windows_golden_belongs_to_a_replayed_family() {
    let slice = load("windows");
    slice.assert_floor("windows");
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (id, case) in &slice.cases {
        let family = case["family"].as_str().unwrap_or_default();
        assert!(
            ["lnk", "env", "reg", "icon"].contains(&family),
            "{id}: family {family:?} has no replay"
        );
        assert!(
            id.starts_with(&format!("{family}-")),
            "{id}: id and family disagree"
        );
        *counts.entry(family).or_default() += 1;
    }
    assert_eq!(counts.values().sum::<usize>(), slice.manifest_count);
    println!("windows families: {counts:?}");
}

/// The constants the goldens pin, read off the goldens themselves.
#[test]
fn the_constants_are_the_recorded_spawn() {
    let slice = load("windows");
    let case = &slice.cases["env-url-target"];
    let spawn = &case["spawns"][0];
    assert_eq!(
        POWERSHELL_ARGS.map(str::to_string).to_vec(),
        strings(&spawn["argv"])
    );
    assert_eq!(spawn["stdin"].as_str(), Some(WRITE_SHORTCUT_SCRIPT));
}

// ------------------------------------------------------------------------------- the wide bound

/// What each real PowerShell run gets instead of the shipped 30 s. Single runs of about 12 to 23 s were
/// measured on windows-latest and two more were cut off at 30 s, so this is four times the shipped cap. It
/// is still finite: a PowerShell that truly hangs ends the test.
const REAL_POWERSHELL_BOUND: Duration = Duration::from_secs(120);

/// A `SpecRunner` that widens the writer's bound to [`REAL_POWERSHELL_BOUND`] and changes nothing else. It
/// first checks that the spec arrived with the shipped bound, so a real run still pins what the writer asked
/// for.
struct WideBound<R>(R);

impl<R: SpecRunner> SpecRunner for WideBound<R> {
    fn run(&self, mut spec: ProcSpec, on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        assert_eq!(
            spec.timeout,
            Some(WRITE_SHORTCUT_TIMEOUT),
            "the bound the spec arrived with"
        );
        spec.timeout = Some(REAL_POWERSHELL_BOUND);
        let run = self.0.run(spec, on_line);
        Box::pin(async move {
            let output = run.await;
            // The writer's own words for a timed-out run name the shipped 30000ms, so name the real bound.
            assert!(
                !output.timed_out,
                "the child did not exit within {REAL_POWERSHELL_BOUND:?}: {}",
                output.stderr
            );
            output
        })
    }
}

#[tokio::test]
async fn the_wide_bound_changes_only_the_timeout() {
    let home = FakeHome::new("gamelib-lnk-bound-");
    let lnk = home.root().join("a.lnk");
    let details = ShortcutDetails {
        target: launch_url("2951630", "steam", true),
        ..ShortcutDetails::default()
    };
    let env = base_env();
    let answer = SpecOutput {
        code: Some(0),
        ..SpecOutput::default()
    };
    // Neither run leaves a `.lnk`: one left by the first would make the writer refuse the second.
    let plain = LnkRunner::new(answer.clone(), false);
    let wide = WideBound(LnkRunner::new(answer, false));
    let plain_result = write_windows_shortcut(&plain, &env, None, &lnk, &details).await;
    let wide_result = write_windows_shortcut(&wide, &env, None, &lnk, &details).await;
    assert_eq!(wide_result, plain_result, "the outcome");

    let plain = plain.spawns();
    let mut wide = wide.0.spawns();
    assert_eq!((plain.len(), wide.len()), (1, 1), "one spawn each");
    assert_eq!(plain[0].timeout, Some(WRITE_SHORTCUT_TIMEOUT));
    assert_eq!(wide[0].timeout, Some(REAL_POWERSHELL_BOUND));
    assert!(wide[0].timeout > plain[0].timeout, "the bound is not wider");
    wide[0].timeout = plain[0].timeout;
    assert_eq!(wide, plain, "something besides the timeout differs");
}

#[tokio::test]
#[should_panic(expected = "did not exit within 120s")]
async fn the_wide_bound_names_itself_when_a_run_times_out() {
    let runner = WideBound(LnkRunner::new(
        SpecOutput {
            timed_out: true,
            ..SpecOutput::default()
        },
        false,
    ));
    let mut spec = ProcSpec::new("shortcuts-lnk", "powershell.exe");
    spec.timeout = Some(WRITE_SHORTCUT_TIMEOUT);
    runner.run(spec, None).await;
}

// ------------------------------------------------------------------------------- the icon chain

/// The oracle's `readdir` spy: the install root lists `filler` fake files first, then the real entries
/// sorted by name; every other directory is the real one. Reads are cut at `limit` like the real seam.
struct FillerFs {
    root: PathBuf,
    filler: usize,
}

impl IconFs for FillerFs {
    fn read_dir(&self, dir: &Path, limit: usize) -> io::Result<Vec<DirItem>> {
        if dir != self.root {
            return RealFs.read_dir(dir, limit);
        }
        let mut real = RealFs.read_dir(dir, usize::MAX)?;
        real.sort_by(|a, b| a.name.encode_utf16().cmp(b.name.encode_utf16()));
        let filler = (0..self.filler).map(|i| DirItem {
            name: format!("filler-{i:05}.dat"),
            kind: EntryKind::File,
        });
        Ok(filler.chain(real).take(limit).collect())
    }

    fn file_len(&self, path: &Path) -> io::Result<u64> {
        RealFs.file_len(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        RealFs.is_file(path)
    }
}

/// The golden's path form: the profile as `<HOME>`, the Windows separator.
fn windows_form(path: &Path, home: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    let home = home.to_string_lossy();
    let rest = text.strip_prefix(home.as_ref()).unwrap_or(&text);
    let prefix = if rest.len() == text.len() {
        ""
    } else {
        "<HOME>"
    };
    format!("{prefix}{rest}").replace('/', "\\")
}

#[test]
fn the_icon_chain_replays_every_icon_golden() {
    let slice = load("windows");
    let cases = slice.family("icon");
    assert!(cases.len() >= 30, "only {} icon goldens", cases.len());
    let mut failures = Vec::new();
    let mut by_source: BTreeMap<String, usize> = BTreeMap::new();
    for (id, case) in &cases {
        let input = &case["input"];
        let home = FakeHome::new("gamelib-icon-");
        let games = home.root().join("Games");
        let install_root = input["installDirectory"]
            .as_str()
            .map(|dir| games.join(dir));
        if let Some(root) = &install_root {
            fs::create_dir_all(root).expect("install root");
            for (relative, size) in input["files"].as_object().expect("files") {
                let target = root.join(relative.trim_end_matches('/'));
                if relative.ends_with('/') {
                    fs::create_dir_all(&target).expect("a directory");
                } else {
                    fs::create_dir_all(target.parent().expect("parent")).expect("parents");
                    fs::write(&target, vec![0u8; size.as_u64().expect("a size") as usize])
                        .expect("a file");
                }
            }
        }
        let shell = match input["shell"].as_str().expect("shell") {
            "file" => {
                let path = home.root().join("gamelib-shell.exe");
                fs::write(&path, [0u8; 8]).expect("shell exe");
                Some(path)
            }
            "not-exe" => {
                let path = home.root().join("gamelib-shell");
                fs::write(&path, [0u8; 8]).expect("shell file");
                Some(path)
            }
            "missing" => Some(home.root().join("gamelib-shell-missing.exe")),
            // The oracle's getter threw: the shell has no exe.
            "throws" => None,
            other => panic!("{id}: shell kind {other}"),
        };
        let store_executable =
            input["storeExecutable"]
                .as_str()
                .map(|value| match value.strip_prefix("abs:") {
                    Some(file) => {
                        let path = games.join(file);
                        fs::create_dir_all(&games).expect("games");
                        fs::write(&path, [0u8; 10]).expect("the absolute store exe");
                        path.to_string_lossy().into_owned()
                    }
                    None => value.to_string(),
                });
        let game = IconGame {
            title: input["title"].as_str().expect("title").to_string(),
            install_path: install_root.clone(),
            store_executable,
            gog_app_name: None,
        };
        let filler = input["injectedEntriesBeforeTheRealOnes"]
            .as_u64()
            .unwrap_or(0) as usize;
        let got = match &install_root {
            Some(root) if filler > 0 => resolve_with(
                &FillerFs {
                    root: root.clone(),
                    filler,
                },
                &game,
                shell.as_deref(),
            ),
            _ => resolve_with(&RealFs, &game, shell.as_deref()),
        };
        match (got, case["answer"].as_object()) {
            (None, None) => {}
            (Some(icon), Some(want)) => {
                *by_source
                    .entry(icon.source.as_str().to_string())
                    .or_default() += 1;
                let got_path = windows_form(&icon.icon, home.root());
                let want_path = want["icon"].as_str().expect("an icon path");
                if got_path != want_path
                    || i64::from(icon.icon_index) != want["iconIndex"].as_i64().unwrap_or(-1)
                    || Some(icon.source.as_str()) != want["source"].as_str()
                {
                    failures.push(format!(
                        "{id}: {got_path} ({}) want {want_path} ({})",
                        icon.source.as_str(),
                        want["source"]
                    ));
                }
            }
            (got, want) => failures.push(format!("{id}: {got:?} want {want:?}")),
        }
    }
    println!("icon goldens replayed: {} {by_source:?}", cases.len());
    // The chain is exercised at every link, not only the first.
    for source in ["store-executable", "install-dir", "gamelib-shell"] {
        assert!(
            by_source.contains_key(source),
            "no golden resolved to {source}"
        );
    }
    assert!(
        failures.is_empty(),
        "icon mismatches:\n{}",
        failures.join("\n")
    );
}

#[tokio::test]
async fn the_async_wrapper_scans_on_the_blocking_pool() {
    let home = FakeHome::new("gamelib-icon-async-");
    let root = home.root().join("Zeta");
    fs::create_dir_all(&root).expect("root");
    fs::write(root.join("Zeta.exe"), [0u8; 4]).expect("exe");
    let game = IconGame {
        title: "Zeta".to_string(),
        install_path: Some(root.clone()),
        store_executable: None,
        ..IconGame::default()
    };
    let icon = resolve_windows_shortcut_icon(game, None)
        .await
        .expect("the install scan finds the exe");
    assert_eq!(icon.icon, root.join("Zeta.exe"));
    assert_eq!(icon.source, IconSource::InstallDir);
}

// ------------------------------------------------------------------------- the real PowerShell

/// The environment a real PowerShell run gets, and `%SystemRoot%`: the system variables PowerShell needs to
/// start and to compile the helper, and the profile-relative ones pointing into the fake profile. Nothing
/// touches the operator's Desktop or Start Menu: PowerShell gets only this environment (`replace_env`), and
/// `-NoProfile` keeps its own profile out of it.
#[cfg(windows)]
fn real_powershell_env(home: &FakeHome) -> (Vec<(String, String)>, Option<PathBuf>) {
    let tmp = home.root().join("tmp");
    fs::create_dir_all(&tmp).expect("temp folder");
    // PowerShell needs the system variables to start and to compile the helper; the profile-relative
    // ones point into the fake profile.
    let mut env: Vec<(String, String)> = Vec::new();
    for name in [
        "SystemRoot",
        "windir",
        "PATH",
        "PATHEXT",
        "ComSpec",
        "PROCESSOR_ARCHITECTURE",
    ] {
        if let Ok(value) = std::env::var(name) {
            env.push((name.to_string(), value));
        }
    }
    for (name, path) in home.env() {
        env.push((name.to_string(), path.to_string_lossy().into_owned()));
    }
    env.push(("TEMP".to_string(), tmp.to_string_lossy().into_owned()));
    env.push(("TMP".to_string(), tmp.to_string_lossy().into_owned()));
    let system_root = std::env::var("SystemRoot").ok().map(PathBuf::from);
    // Only Windows PowerShell's own modules. The fake profile has an empty LOCALAPPDATA, so PowerShell 5.1
    // has no module-analysis cache and rescans every folder on PSModulePath to find the module behind
    // `Add-Type`. On windows-latest the machine value includes the Az module set, and that scan took 23 to
    // 28 s (measured 2026-11-26), enough to pass WRITE_SHORTCUT_TIMEOUT's 30 s on a loaded runner. A real
    // profile keeps that cache, and the app hands PowerShell its whole process environment
    // (`expansion_env`), so this is about the test's empty profile, not the app. Limiting the module path
    // was not enough on its own: both failing runs had it, and a run still takes about 12 to 23 s. See
    // `REAL_POWERSHELL_BOUND`.
    if let Some(root) = &system_root {
        let modules = root
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("Modules");
        env.push((
            "PSModulePath".to_string(),
            modules.to_string_lossy().into_owned(),
        ));
    }
    (env, system_root)
}

/// `text` as the UTF-16LE bytes a shell link stores it in.
#[cfg(windows)]
fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// True when `needle` occurs in `bytes`.
#[cfg(windows)]
fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// A real run: PowerShell compiles the helper and writes a `.lnk` into a fresh temp profile, and the
/// file holds the UTF-16LE bytes of the launch URL (the creation proof 94-18 relies on).
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_real_powershell_run_writes_a_lnk_holding_the_launch_url() {
    use gamelib_proc::spec::SpecProcRunner;

    let home = FakeHome::new("gamelib-lnk-real-");
    let desktop = home.root().join("Desktop");
    fs::create_dir_all(&desktop).expect("desktop folder");
    // The non-ASCII leaf proves the UTF-16 path survives the environment and the COM boundary.
    let lnk = desktop.join("\u{5E7B}\u{60F3} \u{1F3AE}.lnk");
    let (env, system_root) = real_powershell_env(&home);

    let url = launch_url("2951630", "steam", true);
    let details = ShortcutDetails {
        target: url.clone(),
        ..ShortcutDetails::default()
    };
    let runner = WideBound(SpecProcRunner);
    let result =
        write_windows_shortcut(&runner, &env, system_root.as_deref(), &lnk, &details).await;
    assert_eq!(result, Ok(()), "the real PowerShell run");
    let bytes = fs::read(&lnk).expect("the .lnk was written");
    assert!(
        holds(&bytes, &utf16le("gamelib://launch?appName=")),
        "the .lnk holds no UTF-16LE launch URL ({} bytes)",
        bytes.len()
    );
    assert!(
        holds(&bytes, &utf16le(&url)),
        "the .lnk's arguments are not the whole URL"
    );
}

/// The second real run (quick 261203-7fz): PowerShell writes a `.lnk` the way Electron's
/// `shell.writeShortcutLink` did, the URL as the link TARGET with empty arguments (`SetPath(url)`, `Save`).
/// Windows stores such a target with a slash added (`gamelib://launch/?appName=`), which `is_gamelib_lnk`
/// proves, and an add over it rewrites it to the current form. This is the live evidence that the 218 bytes
/// typed into `proof.rs` are what Windows writes.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_real_re_add_rewrites_an_electron_era_lnk() {
    use gamelib_proc::spec::SpecProcRunner;
    use gamelib_shortcuts::proof::is_gamelib_lnk;

    let home = FakeHome::new("gamelib-lnk-real-");
    let desktop = home.root().join("Desktop");
    fs::create_dir_all(&desktop).expect("desktop folder");
    let lnk = desktop.join("Electron Era.lnk");
    let (env, system_root) = real_powershell_env(&home);
    let url = launch_url("2951630", "steam", true);

    // The Electron call: the raw URL as the target, no arguments.
    let mut seed_env = env.clone();
    for (name, value) in [
        ("GAMELIB_LNK_PATH", lnk.to_string_lossy().into_owned()),
        ("GAMELIB_LNK_TARGET", url.clone()),
        ("GAMELIB_LNK_ARGS", String::new()),
        ("GAMELIB_LNK_ICON", String::new()),
        ("GAMELIB_LNK_ICON_INDEX", "0".to_string()),
    ] {
        seed_env.push((name.to_string(), value));
    }
    let mut spec = ProcSpec::new("shortcuts-lnk", "powershell.exe");
    spec.argv = POWERSHELL_ARGS.iter().map(|a| (*a).to_string()).collect();
    spec.env = seed_env;
    spec.replace_env = true;
    spec.stdin = Some(WRITE_SHORTCUT_SCRIPT.to_string());
    spec.timeout = Some(WRITE_SHORTCUT_TIMEOUT);
    spec.hide_window = true;
    let runner = WideBound(SpecProcRunner);
    let seeded = runner.run(spec, None).await;
    assert_eq!(
        seeded.code,
        Some(0),
        "seeding the Electron-era link: {}",
        seeded.stderr
    );

    let bytes = fs::read(&lnk).expect("the seeded .lnk");
    assert!(
        holds(&bytes, &utf16le("gamelib://launch/?appName=")),
        "Windows did not store the slash form ({} bytes)",
        bytes.len()
    );
    assert!(
        !holds(&bytes, &utf16le("gamelib://launch?appName=")),
        "the no-slash form is in the link too"
    );
    assert!(is_gamelib_lnk(&lnk), "the Electron-era link is GameLib's");

    let details = ShortcutDetails {
        target: url.clone(),
        ..ShortcutDetails::default()
    };
    let result =
        write_windows_shortcut(&runner, &env, system_root.as_deref(), &lnk, &details).await;
    assert_eq!(result, Ok(()), "the re-add over the Electron-era link");
    let rewritten = fs::read(&lnk).expect("the rewritten .lnk");
    assert!(
        holds(&rewritten, &utf16le(&url)),
        "the rewritten link's arguments are not the whole URL"
    );
}
