//! The scripted doubles the overlay's preparation replays run over (97.2-04; 97.2-05 and 97.2-06 reuse them).
//!
//! One [`Recorder`] is shared by every double of a case, so the effects the Rust makes land in ONE ordered list, in the shape
//! the oracle rig (`steamBridgeOracle/overlayRig.ts`) records them: `calls`, each with `logsBefore` (how many log lines had
//! been logged when it was made), and `logs`, every line the preparation logged. The replay holds both to the recording, so
//! the order of an effect against a log line is held too (Pitfall 12).
//!
//! - [`ScriptedOverlaySteps`]: [`OverlaySteps`] answered from the recording (the policy's two reads, the CrossOver locator, the
//!   bridge settings read, the wineserver end). The answers of the reads that have a recorded reply come from it; what the
//!   Rust asks of them is what is compared;
//! - [`RecordingOverlayState`]: [`OverlayStatePort`] that records each push and answers the recorded reply;
//! - [`RecordingNotices`]: [`NoticePorts`] that logs every line and toast into the recorder, copy from the shipped English
//!   catalogue (the recorder ran over it);
//! - [`ScriptedTools`]: the clone core's [`RunToolPort`], answered from the recorded tool runs in order. A scripted `cp`
//!   does what the recorded reply's `effect` names to the disk (the rig's `cpReply`), so a build finds the clone it asked for;
//! - [`FixedSource`]: the [`SettingsSource`] the registered runner's settings start from.
//!
//! The seeding helpers rebuild a case's tree from its golden seed alone.

#![allow(dead_code)]

use std::collections::VecDeque;
#[cfg(unix)]
use std::fs;
// Unix only: the tree helpers below seed modes and links, and every test that uses them is `#![cfg(unix)]`. Recorder,
// FixedSource and the recording states stay portable, because golden_session_reactions and real_crossover use them on Windows.
#[cfg(unix)]
use std::os::unix::fs::{symlink, PermissionsExt};
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
#[cfg(unix)]
use std::time::{Duration, UNIX_EPOCH};

use gamelib_core::process::BoxFuture;
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::clone::ports::{RunToolPort, ToolRun};
use gamelib_steambridge::head::notices::notify_line;
use gamelib_steambridge::head::ports::{NoticePorts, SettingsSource};
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::steps::{OverlayStatePort, OverlaySteps, PushRefused};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

#[cfg(unix)]
use super::Case;
use super::FakeHome;

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The ordered effects and log lines of one case.
#[derive(Default)]
pub struct Recorder {
    calls: Mutex<Vec<Value>>,
    logs: Mutex<Vec<(String, String)>>,
}

impl Recorder {
    pub fn new() -> Arc<Recorder> {
        Arc::new(Recorder::default())
    }

    /// Records one effect, stamping it with how many lines were logged before it.
    pub fn call(&self, mut call: Value) {
        call["logsBefore"] = json!(locked(&self.logs).len());
        locked(&self.calls).push(call);
    }

    pub fn log(&self, level: &str, line: &str) {
        locked(&self.logs).push((level.to_string(), line.to_string()));
    }

    pub fn calls(&self) -> Vec<Value> {
        locked(&self.calls).clone()
    }

    /// The lines logged, `[{ level, line }]`, as the recording holds them.
    pub fn logs(&self) -> Vec<Value> {
        locked(&self.logs)
            .iter()
            .map(|(level, line)| json!({ "level": level, "line": line }))
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// The overlay steps
// ---------------------------------------------------------------------------------------------

/// What a case's recording answers the steps with.
pub struct StepScript {
    /// The title's stored `steamOverlayOverride`: `None` for none.
    pub stored_override: Option<Value>,
    pub known_fix_off: bool,
    /// Both policy reads fail (the TypeScript's `overlay policy failed` arm).
    pub policy_throws: bool,
    /// What the CrossOver locator answers (HOME already expanded).
    pub cx_bin_dir: Option<String>,
    /// The recorded `bridge-settings` calls, in order: `{ result }` or `{ threw: true }` (HOME already expanded).
    pub settings: Vec<Value>,
    /// The recorded `killed` of each wineserver end, in order.
    pub killed: Vec<bool>,
}

impl StepScript {
    /// The script a case's recording holds: its input's policy members and its recorded calls' answers.
    pub fn of(input: &Value, calls: &[Value], home: &FakeHome) -> StepScript {
        let of_kind =
            |kind: &str| -> Vec<&Value> { calls.iter().filter(|c| c["kind"] == kind).collect() };
        StepScript {
            stored_override: match input["override"].as_str() {
                Some("on") => Some(json!("on")),
                Some("off") => Some(json!("off")),
                Some(_) => Some(json!("maybe")),
                None => None,
            },
            known_fix_off: input["knownFixOff"].as_bool() == Some(true),
            policy_throws: input["policyThrows"].as_bool() == Some(true),
            cx_bin_dir: of_kind("cx-bin-dir")
                .first()
                .and_then(|c| c["reply"].as_str())
                .map(|text| home.expand_text(text)),
            settings: of_kind("bridge-settings")
                .into_iter()
                .map(|c| home.expand(c))
                .collect(),
            killed: of_kind("stop")
                .into_iter()
                .map(|c| c["killed"].as_bool().unwrap_or(true))
                .collect(),
        }
    }
}

/// [`OverlaySteps`] over a [`StepScript`], recording what the Rust asks.
pub struct ScriptedOverlaySteps {
    recorder: Arc<Recorder>,
    script: StepScript,
    settings: Mutex<VecDeque<Value>>,
    killed: Mutex<VecDeque<bool>>,
    /// What a `bridge-settings` read past the recording answers (a problem is noted).
    problems: Mutex<Vec<String>>,
}

impl ScriptedOverlaySteps {
    pub fn new(recorder: Arc<Recorder>, script: StepScript) -> Arc<ScriptedOverlaySteps> {
        let settings = script.settings.iter().cloned().collect();
        let killed = script.killed.iter().copied().collect();
        Arc::new(ScriptedOverlaySteps {
            recorder,
            script,
            settings: Mutex::new(settings),
            killed: Mutex::new(killed),
            problems: Mutex::new(Vec::new()),
        })
    }

    /// What went wrong beyond the compared calls: reads past the recording.
    pub fn problems(&self) -> Vec<String> {
        locked(&self.problems).clone()
    }
}

fn facts_json(facts: Option<&BottleFacts>) -> Value {
    match facts {
        None => Value::Null,
        Some(f) => json!({
            "protectedNames": f.protected_names,
            "drmRunnerBinDir": f.drm_runner_bin_dir,
            "registeredWineserverBin": f.registered_wineserver_bin,
            "hintWineBins": f.hint_wine_bins,
        }),
    }
}

impl OverlaySteps for ScriptedOverlaySteps {
    fn stored_override(&self, _app_id: &str) -> Result<Option<Value>, &'static str> {
        if self.script.policy_throws {
            return Err("scripted");
        }
        Ok(self.script.stored_override.clone())
    }

    fn known_fix_overlay_off(&self, _app_id: &str) -> Result<bool, &'static str> {
        if self.script.policy_throws {
            return Err("scripted");
        }
        Ok(self.script.known_fix_off)
    }

    fn crossover_bin_dir(&self) -> BoxFuture<Option<String>> {
        let reply = self.script.cx_bin_dir.clone();
        self.recorder
            .call(json!({ "kind": "cx-bin-dir", "reply": reply }));
        Box::pin(async move { reply })
    }

    fn bridge_bottle_settings(&self, _app_id: &str) -> Result<GameSettingsView, &'static str> {
        let Some(next) = locked(&self.settings).pop_front() else {
            locked(&self.problems)
                .push("a bridge settings read the recording does not hold".to_string());
            return Err("unscripted");
        };
        if next["threw"] == json!(true) {
            self.recorder
                .call(json!({ "kind": "bridge-settings", "threw": true }));
            return Err("scripted");
        }
        self.recorder.call(json!({
            "kind": "bridge-settings",
            "result": next["result"],
        }));
        serde_json::from_value(next["result"].clone()).map_err(|_| "unreadable")
    }

    fn end_session_with(
        &self,
        app_id: String,
        bottle: Option<String>,
        facts: Option<BottleFacts>,
        runner_bin_dir: Option<PathBuf>,
        timeout_ms: u64,
    ) -> BoxFuture<()> {
        let killed = locked(&self.killed).pop_front().unwrap_or(true);
        let mut request = Map::new();
        request.insert("mode".into(), json!("end-with"));
        if let Some(bottle) = bottle {
            request.insert("bottleName".into(), json!(bottle));
        }
        if let Some(dir) = runner_bin_dir {
            request.insert("runnerBinDir".into(), json!(dir.to_string_lossy()));
        }
        request.insert("timeoutMs".into(), json!(timeout_ms));
        request.insert("appId".into(), json!(app_id));
        request.insert("facts".into(), facts_json(facts.as_ref()));
        self.recorder
            .call(json!({ "kind": "stop", "request": request, "killed": killed }));
        Box::pin(async {})
    }
}

// ---------------------------------------------------------------------------------------------
// The engine pushes
// ---------------------------------------------------------------------------------------------

/// [`OverlayStatePort`] answering the recorded `publish-notice` replies in order: a boolean, or `{ reject }` for a push the
/// engine refused.
pub struct RecordingOverlayState {
    recorder: Arc<Recorder>,
    replies: Mutex<VecDeque<Value>>,
}

impl RecordingOverlayState {
    pub fn new(recorder: Arc<Recorder>, calls: &[Value]) -> Arc<RecordingOverlayState> {
        let replies = calls
            .iter()
            .filter(|c| c["kind"] == "publish-notice")
            .map(|c| c["reply"].clone())
            .collect();
        Arc::new(RecordingOverlayState {
            recorder,
            replies: Mutex::new(replies),
        })
    }

    fn push(&self, request: Value) -> Result<bool, PushRefused> {
        let reply = locked(&self.replies).pop_front().unwrap_or(json!(true));
        self.recorder
            .call(json!({ "kind": "publish-notice", "request": request, "reply": reply.clone() }));
        match reply.as_bool() {
            Some(published) => Ok(published),
            None => Err(PushRefused),
        }
    }
}

impl OverlayStatePort for RecordingOverlayState {
    fn publish_overlay_notice(
        &self,
        app_id: String,
        step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        let answer = self.push(json!({
            "runner": "steam",
            "appName": app_id,
            "step": step.as_str(),
        }));
        Box::pin(async move { answer })
    }

    fn publish_overlay_exit_notice(&self, app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        let answer = self.push(json!({ "runner": "steam", "appName": app_id }));
        Box::pin(async move { answer })
    }
}

// ---------------------------------------------------------------------------------------------
// The notices
// ---------------------------------------------------------------------------------------------

/// [`NoticePorts`] logging into the recorder. Every toast is a recorded `notify` call followed by the line the host logs for it.
pub struct RecordingNotices {
    recorder: Arc<Recorder>,
    catalog: Catalog,
}

impl RecordingNotices {
    pub fn new(recorder: Arc<Recorder>, catalog: Catalog) -> Arc<RecordingNotices> {
        Arc::new(RecordingNotices { recorder, catalog })
    }
}

impl NoticePorts for RecordingNotices {
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.catalog.t_unescaped(key, default, params)
    }

    fn info(&self, line: &str) {
        self.recorder.log("info", line);
    }

    fn warn(&self, line: &str) {
        self.recorder.log("warn", line);
    }

    fn notify(&self, title: &str, body: &str) {
        self.recorder
            .call(json!({ "kind": "notify", "title": title, "body": body }));
        self.recorder.log("info", &notify_line(title));
    }

    fn raise_main_window(&self) {}

    fn new_ack_id(&self) -> String {
        "ack".to_string()
    }

    fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}

    fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
        false
    }

    fn claim_drm_notice(&self, _key: &str) -> bool {
        true
    }

    fn send_frame(&self, _channel: &str, _payload: Value) {}

    fn send_status(&self, _payload: Value) {}

    fn library_title(&self, _app_id: &str) -> String {
        String::new()
    }

    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("unscripted".to_string())
    }

    fn notice_seq_last(&self) -> f64 {
        0.0
    }

    fn set_notice_seq_last(&self, _last: f64) {}
}

// ---------------------------------------------------------------------------------------------
// The clone core's tools
// ---------------------------------------------------------------------------------------------

/// The clone core's [`RunToolPort`], answered from the recorded `tool` calls' replies in order. The Rust's run is recorded as
/// a `tool` call (argv, timeout, the reply it was given); a run past the recording is refused and noted.
pub struct ScriptedTools {
    recorder: Arc<Recorder>,
    replies: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
    /// The quit token cancelled when the clone's `cp` starts (a quit mid-clone), if the case asks for it.
    quit_on_cp: Mutex<Option<CancellationToken>>,
}

impl ScriptedTools {
    pub fn new(recorder: Arc<Recorder>, calls: &[Value], home: &FakeHome) -> Arc<ScriptedTools> {
        let replies = calls
            .iter()
            .filter(|c| c["kind"] == "tool")
            .map(|c| home.expand(&c["reply"]))
            .collect();
        Arc::new(ScriptedTools {
            recorder,
            replies: Mutex::new(replies),
            problems: Mutex::new(Vec::new()),
            quit_on_cp: Mutex::new(None),
        })
    }

    pub fn problems(&self) -> Vec<String> {
        locked(&self.problems).clone()
    }

    /// GameLib quits while the clone's `cp` runs: `token` is cancelled when it starts, and the run ends aborted, as the
    /// production tool port ends a run the quit token cancelled.
    pub fn quit_on_cp(&self, token: CancellationToken) {
        *locked(&self.quit_on_cp) = Some(token);
    }
}

fn tool_run_of(reply: &Value) -> ToolRun {
    ToolRun {
        code: reply["code"].as_i64().map(|c| c as i32),
        stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
        stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
        timed_out: reply["timedOut"].as_bool().unwrap_or(false),
        aborted: reply["aborted"].as_bool().unwrap_or(false),
        refused: false,
    }
}

impl RunToolPort for ScriptedTools {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        _cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        let mut argv = vec![tool.to_string()];
        argv.extend(args);
        if tool == "/bin/cp" {
            if let Some(token) = locked(&self.quit_on_cp).as_ref() {
                token.cancel();
                self.recorder.call(json!({
                    "kind": "tool",
                    "argv": argv,
                    "timeoutMs": timeout_ms,
                    "reply": { "aborted": true },
                }));
                return Box::pin(async {
                    ToolRun {
                        aborted: true,
                        ..ToolRun::default()
                    }
                });
            }
        }
        let next = locked(&self.replies).pop_front();
        let answer = match next {
            None => {
                locked(&self.problems).push(format!("an unscripted tool run: {argv:?}"));
                self.recorder.call(json!({
                    "kind": "tool",
                    "argv": argv,
                    "timeoutMs": timeout_ms,
                    "reply": { "reject": "unscripted tool run" },
                }));
                ToolRun {
                    refused: true,
                    stderr: "unscripted tool run".to_string(),
                    ..ToolRun::default()
                }
            }
            Some(reply) => {
                #[cfg(unix)]
                if tool == "/bin/cp" {
                    if let Some(effect) = reply["effect"].as_str() {
                        apply_cp_effect(effect, &argv);
                    }
                }
                self.recorder.call(json!({
                    "kind": "tool",
                    "argv": argv,
                    "timeoutMs": timeout_ms,
                    "reply": reply.clone(),
                }));
                tool_run_of(&reply)
            }
        };
        Box::pin(async move { answer })
    }
}

/// What a scripted `cp` does to the disk, named on its recorded reply (`cpReply` of the oracle's rig): copies the tree the
/// way `cp -c -R` or `cp -R -p` does (`copy`, modification times kept; `copy-fresh-mtime`, not), or leaves a half copy.
#[cfg(unix)]
pub fn apply_cp_effect(effect: &str, argv: &[String]) {
    let [.., src, dest] = argv else {
        panic!("a cp without a source and a destination: {argv:?}");
    };
    let (src, dest) = (Path::new(src), Path::new(dest));
    if effect == "half-copy" {
        fs::create_dir_all(dest).expect("make the half-copied destination");
        fs::write(dest.join("half-copied"), "x").expect("write the half-copied file");
        return;
    }
    let target = if dest.is_dir() {
        dest.join(src.file_name().expect("a source name"))
    } else {
        dest.to_path_buf()
    };
    copy_tree(src, &target, effect == "copy").expect("copy the clone tree");
}

#[cfg(unix)]
fn copy_tree(src: &Path, dest: &Path, keep_mtime: bool) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        symlink(fs::read_link(src)?, dest)
    } else if meta.is_dir() {
        fs::create_dir(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dest.join(entry.file_name()), keep_mtime)?;
        }
        fs::set_permissions(dest, meta.permissions())
    } else {
        fs::copy(src, dest)?;
        if keep_mtime {
            fs::File::options()
                .write(true)
                .open(dest)?
                .set_modified(meta.modified()?)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// The settings source
// ---------------------------------------------------------------------------------------------

/// The [`SettingsSource`] a registered runner's settings start from: `global` is the settings the case handed in, and the
/// stock CrossOver wine is `crossover` (the fake HOME's, which the rig's own steam bottle answers too).
pub struct FixedSource {
    pub global: Value,
    pub crossover: Option<Value>,
}

impl SettingsSource for FixedSource {
    fn global_settings(&self) -> Value {
        self.global.clone()
    }

    fn crossover_wine(&self, label: &str) -> Option<Value> {
        self.crossover.as_ref().map(|wine| {
            let mut wine = wine.clone();
            wine["name"] = json!(label);
            wine
        })
    }

    fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
        None
    }

    fn fallback_settings(
        &self,
        _bottle: &str,
        _engine: &NonCrossoverEngine,
        base: &Value,
    ) -> Value {
        base.clone()
    }
}

// ---------------------------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------------------------

/// Builds a case's tree from its golden seed: the files (`FakeHome::for_case` wrote them), then the seed config's
/// directories, modes, links and modification times (`seedCloneTree` of the oracle's rig).
#[cfg(unix)]
pub fn seed_clone_tree(case: &Case, home: &FakeHome) {
    let Some(config) = case.seed_config() else {
        return;
    };
    let at = |rel: &str| {
        rel.split('/')
            .fold(home.path().to_path_buf(), |p, s| p.join(s))
    };
    for dir in config["dirs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        fs::create_dir_all(at(dir.as_str().expect("a dir path"))).expect("seed a directory");
    }
    for (rel, mode) in config["modes"].as_object().into_iter().flatten() {
        let mode = mode.as_u64().expect("a mode") as u32;
        fs::set_permissions(at(rel), fs::Permissions::from_mode(mode)).expect("seed a mode");
    }
    for (rel, target) in config["links"].as_object().into_iter().flatten() {
        let link = at(rel);
        fs::create_dir_all(link.parent().expect("a link has a parent")).expect("seed a link dir");
        symlink(target.as_str().expect("a link target"), link).expect("seed a link");
    }
    for (rel, seconds) in config["mtimes"].as_object().into_iter().flatten() {
        let file = fs::File::options()
            .write(true)
            .open(at(rel))
            .or_else(|_| fs::File::open(at(rel)))
            .expect("open a file to set its mtime");
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds.as_u64().expect("an mtime")))
            .expect("seed an mtime");
    }
}
