//! The replay the `drm_setup` goldens (97.1-09) use, and the scripted sub-steps and notice ports the Rust-only tests of the
//! setup (`golden_drm_setup.rs`, `shutdown_drm.rs`) share.
//!
//! **What a recorded step is.**
//! - `drm_launch_setup`: `input` is `{ appId, appFolder, bottleName, exePath, installRoot, installdir, drmWrapper, cegMarkers,
//!   drmExe, script, seedRegistry? }`; `result` is `{ setup, registryAfter }`; `rust` is every sub-step call in call order
//!   (`drm_setup_<dep>`, the identifying arguments, the scripted reply); `emits` is the `gameStatusUpdate` frames;
//! - `drm_prefetch_downloads`: `input` is `{ appId, appFolder, drmWrapper, cegMarkers, script }`; `result` is `{ setup }`.
//!
//! The scripted answers of `input.script` are built into the Rust types of each sub-step ([`ScriptedSteps`]); the Rust
//! setup is then held to the recorded sub-step calls (channel and arguments, never the reply, which is the script itself),
//! the recorded frames, the recorded answer and the registry the TypeScript left. The runner registry is keyed by the
//! case's one app (`1234`): the TypeScript's registry was one value, and an invalid launch input names another id.
//!
//! The failure notice is the Rust setup's own (the TypeScript's launch body sent it), so it is checked against the recorded
//! answer: a failed step sends exactly one `[bridge-notice]` line naming the recorded step and cause, and nothing else does.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::clone::build::CloneOutcome;
use gamelib_steambridge::clone::detect::{CrossoverAllowed, DetectRefusal};
use gamelib_steambridge::clone::verify::{ready_for, RunnerReady, RunnerSource};
use gamelib_steambridge::drm::component::{ComponentFiles, ComponentReady, ComponentSource};
use gamelib_steambridge::drm::mode::{drm_step_error, DrmStep, DrmStepError};
use gamelib_steambridge::drm::setup::{
    ensure_downloads, run_setup, DrmDownloadsInput, DrmSetupArgs, DrmSetupCtx, SetupFlights,
};
use gamelib_steambridge::drm::stage::{StageAnswer, StageInput, StageOk};
use gamelib_steambridge::drm::steps::{DrmBottleSettings, DrmSteps, OnStart, StepFuture};
use gamelib_steambridge::drm::valve_client::{ValveClientReady, ValveDlls, ValveSource};
use gamelib_steambridge::drm_stamp::Wrapper;
use gamelib_steambridge::head::notices::format_drm_notice_line;
use gamelib_steambridge::head::ports::NoticePorts;
use gamelib_steambridge::head::settings::{RunnerEntry, RunnerKind, RunnerRegistry};
use serde_json::{json, Map, Value};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::{Case, Step};

/// The app every case's registry is read under (the TypeScript's registry was one value).
pub const REGISTRY_APP: &str = "1234";

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn leak(text: &str) -> &'static str {
    Box::leak(text.to_string().into_boxed_str())
}

fn text<'v>(v: &'v Value, key: &str) -> &'v str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("the script has no `{key}` text: {v}"))
}

// ---------------------------------------------------------------------------------------------
// The notice ports
// ---------------------------------------------------------------------------------------------

/// A [`NoticePorts`] that records what it is told and sends nothing anywhere.
#[derive(Default)]
pub struct RecordingNotices {
    pub infos: Mutex<Vec<String>>,
    /// The warning lines (97.2-07: the reactions' notices warn).
    pub warns: Mutex<Vec<String>>,
    /// The frames sent to the renderer, `(channel, payload)` (97.2-07: the direct-launch notices).
    pub frames: Mutex<Vec<(String, Value)>>,
    pub statuses: Mutex<Vec<Value>>,
    pub toasts: Mutex<Vec<(String, String)>>,
    claimed: Mutex<Vec<String>>,
    acks: Mutex<u32>,
}

impl RecordingNotices {
    /// The `[bridge-notice] ... reason=drm-<step>` lines so far (the `dispatched=` line that follows a shown dialog is the
    /// notice's own and is not counted).
    pub fn notice_lines(&self) -> Vec<String> {
        locked(&self.infos)
            .iter()
            .filter(|l| l.starts_with("[bridge-notice]") && l.contains(" reason=drm-"))
            .cloned()
            .collect()
    }

    /// The status frames so far, as the oracle's `emits` hold them.
    pub fn emits(&self) -> Vec<Value> {
        locked(&self.statuses)
            .iter()
            .map(|p| json!({ "channel": "gameStatusUpdate", "args": [p] }))
            .collect()
    }
}

impl NoticePorts for RecordingNotices {
    fn copy(&self, _key: &str, default: &str, params: &Map<String, Value>) -> String {
        let mut out = default.to_string();
        for (name, value) in params {
            out = out.replace(
                &format!("{{{{{name}}}}}"),
                value.as_str().unwrap_or_default(),
            );
        }
        out
    }
    fn info(&self, line: &str) {
        locked(&self.infos).push(line.to_string());
    }
    fn warn(&self, line: &str) {
        locked(&self.warns).push(line.to_string());
    }
    fn notify(&self, title: &str, body: &str) {
        locked(&self.toasts).push((title.to_string(), body.to_string()));
    }
    fn raise_main_window(&self) {}
    fn new_ack_id(&self) -> String {
        let mut n = locked(&self.acks);
        *n += 1;
        format!("ack-{n}")
    }
    fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}
    fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
        true
    }
    fn claim_drm_notice(&self, key: &str) -> bool {
        let mut claimed = locked(&self.claimed);
        if claimed.iter().any(|k| k == key) {
            return false;
        }
        claimed.push(key.to_string());
        true
    }
    fn send_frame(&self, channel: &str, payload: Value) {
        locked(&self.frames).push((channel.to_string(), payload));
    }
    fn send_status(&self, payload: Value) {
        locked(&self.statuses).push(payload);
    }
    fn library_title(&self, _app_id: &str) -> String {
        String::new()
    }
    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("not scripted".to_string())
    }
    fn notice_seq_last(&self) -> f64 {
        0.0
    }
    fn set_notice_seq_last(&self, _last: f64) {}
}

// ---------------------------------------------------------------------------------------------
// The scripted sub-steps
// ---------------------------------------------------------------------------------------------

/// Where a [`Hold`] parks the setup.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HoldAt {
    /// In the CrossOver detection, before any download or progress frame.
    Detect,
    /// In the Valve client step, after its download has started (so after every progress frame).
    Valve,
}

/// Holds a step until released, so a test can start a second setup, or fire the quit token, while the first is in the middle
/// of a step.
#[derive(Clone, Default)]
pub struct Hold {
    pub entered: std::sync::Arc<Notify>,
    pub release: std::sync::Arc<Notify>,
}

/// [`DrmSteps`] answering from a recorded `input.script`.
pub struct ScriptedSteps {
    script: Value,
    calls: Mutex<Vec<Value>>,
    hold: Option<(HoldAt, Hold)>,
}

impl ScriptedSteps {
    pub fn new(script: &Value) -> ScriptedSteps {
        ScriptedSteps {
            script: script.clone(),
            calls: Mutex::new(Vec::new()),
            hold: None,
        }
    }

    /// The same script, held at the CrossOver detection.
    pub fn held(script: &Value, hold: Hold) -> ScriptedSteps {
        ScriptedSteps::held_at(script, HoldAt::Detect, hold)
    }

    /// The same script, held at `at`.
    pub fn held_at(script: &Value, at: HoldAt, hold: Hold) -> ScriptedSteps {
        ScriptedSteps {
            hold: Some((at, hold)),
            ..ScriptedSteps::new(script)
        }
    }

    async fn park(&self, at: HoldAt) {
        if let Some((held_at, hold)) = &self.hold {
            if *held_at == at {
                hold.entered.notify_one();
                hold.release.notified().await;
            }
        }
    }

    /// Every sub-step call so far, `{ channel, args }` each (the recorded entries without their reply).
    pub fn calls(&self) -> Vec<Value> {
        locked(&self.calls).clone()
    }

    pub fn call_count(&self) -> usize {
        locked(&self.calls).len()
    }

    fn record(&self, channel: &str, args: Value) {
        locked(&self.calls).push(json!({ "channel": channel, "args": args }));
    }

    fn answer(&self, key: &str) -> &Value {
        &self.script[key]
    }
}

fn error_of(answer: &Value) -> Option<(&str, &str)> {
    answer
        .get("error")
        .map(|e| (text(e, "step"), text(e, "cause")))
}

fn throws_of(answer: &Value) -> Option<&str> {
    answer.get("throws").and_then(Value::as_str)
}

fn flag(answer: &Value, key: &str) -> bool {
    answer.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn step_error(step: &str, cause: &str) -> DrmStepError {
    drm_step_error(
        DrmStep::from_wire(step).unwrap_or_else(|| panic!("a recorded step word: {step}")),
        cause,
    )
}

fn crossover_of(build: &str) -> CrossoverAllowed {
    let cx_root = "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver".to_string();
    CrossoverAllowed {
        app_path: "/Applications/CrossOver.app".to_string(),
        bin_dir: format!("{cx_root}/bin"),
        cx_root,
        crossover_build: build.to_string(),
        ntdll: None,
        supported_builds: Vec::new(),
    }
}

fn component_of(answer: &Value) -> ComponentReady {
    let dir = PathBuf::from(text(answer, "dir"));
    let build = dir
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("steamclient-layer-cx"))
        .expect("a component dir named for its build")
        .to_string();
    let child = |name: &str| PathBuf::from(format!("{}/{name}", dir.display()));
    ComponentReady {
        id: format!("steamclient-layer-cx{build}"),
        files: ComponentFiles {
            lsteamclient_dll: child("lsteamclient.dll"),
            lsteamclient_so: child("lsteamclient.so"),
            detour_payload: child(&format!("detour-cx{build}.bin")),
            helper_exe: child("steam.exe"),
            licence: child("LICENSE.lsteamclient"),
            notice: child("NOTICE"),
        },
        dir,
        crossover_build: build,
        source: match text(answer, "source") {
            "cache" => ComponentSource::Cache,
            _ => ComponentSource::Download,
        },
    }
}

fn runner_of(answer: &Value) -> RunnerReady {
    let dir = text(answer, "dir");
    let build = dir
        .rsplit('/')
        .next()
        .and_then(|n| n.strip_prefix("crossover-"))
        .expect("a runner dir named for its build");
    let mut runner = ready_for(
        dir,
        build,
        match text(answer, "source") {
            "cache" => RunnerSource::Cache,
            _ => RunnerSource::Clone,
        },
    );
    // The scripted ready value says whether the wineloader is re-signed (default true, as `drmReadyOf` spells it): the overlay
    // rides the DRM clone only then (97.2-06).
    runner.wineloader_resigned = Some(
        answer
            .get("wineloaderResigned")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    );
    runner
}

fn valve_of(answer: &Value) -> ValveClientReady {
    let dir = PathBuf::from(text(answer, "dir"));
    ValveClientReady {
        dlls: ValveDlls {
            steamclient64: dir.join("steamclient64.dll"),
            tier0: dir.join("tier0_s64.dll"),
            vstdlib: dir.join("vstdlib_s64.dll"),
        },
        client_dir: dir,
        manifest_version: text(answer, "version").to_string(),
        source: match text(answer, "source") {
            "cache" => ValveSource::Cache,
            _ => ValveSource::Download,
        },
    }
}

fn paths_of(v: &Value, key: &str) -> Vec<String> {
    v[key]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| s.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn stage_ok_of(ok: &Value) -> StageOk {
    StageOk {
        steam_dir_host: PathBuf::from(text(ok, "steamDirHost")),
        steam_dir_win: text(ok, "steamDirWin").to_string(),
        helper_host_path: PathBuf::from(text(ok, "helperHostPath")),
        helper_win_path: text(ok, "helperWinPath").to_string(),
        steam_client64_win_path: text(ok, "steamClient64WinPath").to_string(),
        restored: paths_of(ok, "restored"),
        removed: paths_of(ok, "removed"),
        foreign_steam_client_left: paths_of(ok, "foreignSteamClientLeft"),
        staged: paths_of(ok, "staged"),
        registry_written: ok["registryWritten"].as_bool().unwrap_or(false),
    }
}

/// The settings the scripted `buildBottleSettings` answers (the rig's `setupBottleSettings`).
fn bottle_settings_of(runner_dir: &str) -> Value {
    json!({
        "wineVersion": {
            "bin": format!("{runner_dir}/CrossOver/bin/wine"),
            "name": "scripted DRM runner",
            "type": "crossover",
        }
    })
}

/// A registry entry whose wine is `<runner_dir>/CrossOver/bin/wine`, the runner a launch registered.
pub fn registry_entry(runner_dir: &str) -> RunnerEntry {
    RunnerEntry {
        kind: RunnerKind::Drm,
        settings: serde_json::from_value(bottle_settings_of(runner_dir))
            .expect("the scripted settings read as game settings"),
    }
}

impl DrmSteps for ScriptedSteps {
    fn mac_steam_running(&self) -> StepFuture<'_, Result<bool, &'static str>> {
        Box::pin(async move {
            self.record("drm_setup_steam_check", json!([]));
            let steam = self.answer("steam");
            match throws_of(steam) {
                Some(why) => Err(leak(why)),
                None => Ok(steam.as_bool().expect("a scripted steam answer")),
            }
        })
    }

    fn detect_crossover<'a>(
        &'a self,
        app_folder: &'a Path,
    ) -> StepFuture<'a, Result<CrossoverAllowed, DetectRefusal>> {
        Box::pin(async move {
            self.park(HoldAt::Detect).await;
            self.record(
                "drm_setup_detect_crossover",
                json!([app_folder.to_string_lossy()]),
            );
            let a = self.answer("crossover");
            match error_of(a) {
                Some((step, cause)) => Err(DetectRefusal {
                    step: leak(step),
                    cause: cause.to_string(),
                }),
                None => Ok(crossover_of(text(a, "build"))),
            }
        })
    }

    fn ensure_component<'a>(
        &'a self,
        app_folder: &'a Path,
        crossover_build: &'a str,
        on_fetch_start: OnStart<'a>,
    ) -> StepFuture<'a, Result<ComponentReady, DrmStepError>> {
        Box::pin(async move {
            self.record(
                "drm_setup_ensure_component",
                json!([app_folder.to_string_lossy(), crossover_build]),
            );
            let a = self.answer("component");
            if flag(a, "fetchStart") {
                on_fetch_start();
            }
            match error_of(a) {
                Some((step, cause)) => Err(step_error(step, cause)),
                None => Ok(component_of(a)),
            }
        })
    }

    fn ensure_runner<'a>(
        &'a self,
        app_folder: &'a Path,
        crossover: &'a CrossoverAllowed,
        component_dir: &'a Path,
        on_clone_start: OnStart<'a>,
        _token: &'a CancellationToken,
    ) -> StepFuture<'a, CloneOutcome> {
        Box::pin(async move {
            self.record(
                "drm_setup_ensure_runner",
                json!([
                    app_folder.to_string_lossy(),
                    crossover.crossover_build,
                    component_dir.to_string_lossy()
                ]),
            );
            let a = self.answer("runner");
            if flag(a, "cloneStart") {
                on_clone_start();
            }
            match error_of(a) {
                Some((step, cause)) => CloneOutcome::Failed {
                    step: leak(step),
                    cause: cause.to_string(),
                },
                None => CloneOutcome::Ready(runner_of(a)),
            }
        })
    }

    fn ensure_valve_client<'a>(
        &'a self,
        app_folder: &'a Path,
        on_fetch_start: OnStart<'a>,
    ) -> StepFuture<'a, Result<ValveClientReady, DrmStepError>> {
        Box::pin(async move {
            self.record(
                "drm_setup_ensure_valve_client",
                json!([app_folder.to_string_lossy()]),
            );
            let a = self.answer("valve");
            if flag(a, "fetchStart") {
                on_fetch_start();
            }
            self.park(HoldAt::Valve).await;
            match error_of(a) {
                Some((step, cause)) => Err(step_error(step, cause)),
                None => Ok(valve_of(a)),
            }
        })
    }

    fn build_bottle_settings(
        &self,
        app_id: &str,
        runner: &RunnerReady,
    ) -> Result<DrmBottleSettings, &'static str> {
        self.record(
            "drm_setup_build_bottle_settings",
            json!([app_id, runner.runner_dir, "bin/wine+CX_BOTTLE"]),
        );
        if let Some(why) = self.script.get("settings").and_then(throws_of) {
            return Err(leak(why));
        }
        // A launch replay (97.1-10) scripts the settings in full (`bottleSettings`): the head reads the bottle's name off them.
        let value = match self.script.get("bottleSettings") {
            Some(full) if full.is_object() => full.clone(),
            _ => bottle_settings_of(&runner.runner_dir),
        };
        Ok(DrmBottleSettings {
            entry: registry_entry(&runner.runner_dir),
            value,
        })
    }

    fn bottle_dir(&self, bottle_name: &str) -> PathBuf {
        PathBuf::from(format!("/home/tester/bottles/{bottle_name}"))
    }

    fn default_steam_path(&self) -> Option<String> {
        None
    }

    fn stage_bottle<'a>(
        &'a self,
        input: &'a StageInput,
        _cancel: &'a CancellationToken,
    ) -> StepFuture<'a, StageAnswer> {
        Box::pin(async move {
            let strings = |dirs: &[PathBuf]| -> Vec<String> {
                dirs.iter()
                    .map(|d| d.to_string_lossy().into_owned())
                    .collect()
            };
            self.record(
                "drm_setup_stage_bottle",
                json!([{
                    "appId": input.app_id,
                    "bottleName": input.bottle_name,
                    "exePath": input.exe_path.to_string_lossy(),
                    "installRoot": input.install_root.to_string_lossy(),
                    "installdir": input.installdir,
                    "valveClientDir": input.valve_client_dir.to_string_lossy(),
                    "componentDir": input.component_dir.to_string_lossy(),
                    "extraExeDirs": strings(&input.extra_exe_dirs),
                    "stageLogDir": input.stage_log_dir.as_ref().map(|d| d.to_string_lossy().into_owned()),
                    "bottleSettings": input.settings,
                }]),
            );
            let a = self.answer("stage");
            match error_of(a) {
                Some((step, cause)) => Err(step_error(step, cause)),
                None => Ok(stage_ok_of(&a["ok"])),
            }
        })
    }

    fn end_bottle_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        _runner_bin_dir: &'a str,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool> {
        Box::pin(async move {
            self.record(
                "drm_setup_end_bottle_session",
                json!([app_id, bottle_name, timeout_ms]),
            );
            true
        })
    }

    fn end_stock_bottle_session<'a>(
        &'a self,
        app_id: &'a str,
        bottle_name: &'a str,
        timeout_ms: u64,
    ) -> StepFuture<'a, bool> {
        Box::pin(async move {
            self.record(
                "drm_setup_end_stock_bottle_session",
                json!([app_id, bottle_name, timeout_ms]),
            );
            true
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Building the setup's inputs from a recorded step
// ---------------------------------------------------------------------------------------------

fn wrapper_of(v: &Value) -> Option<Wrapper> {
    match v["drmWrapper"].as_str() {
        Some("steamstub") => Some(Wrapper::Steamstub),
        Some("none") => Some(Wrapper::None),
        _ => None,
    }
}

/// The setup's args from a recorded launch step's `input`.
pub fn args_of(input: &Value) -> DrmSetupArgs {
    DrmSetupArgs {
        app_id: text(input, "appId").to_string(),
        app_folder: PathBuf::from(text(input, "appFolder")),
        bottle_name: text(input, "bottleName").to_string(),
        exe_path: PathBuf::from(text(input, "exePath")),
        install_root: PathBuf::from(text(input, "installRoot")),
        installdir: text(input, "installdir").to_string(),
        wrapper: wrapper_of(input),
        ceg_markers: paths_of(input, "cegMarkers"),
        drm_exe: input["drmExe"].as_str().map(PathBuf::from),
    }
}

/// The prefetch's input from a recorded prefetch step's `input`.
pub fn downloads_input_of(input: &Value) -> DrmDownloadsInput {
    DrmDownloadsInput {
        app_id: text(input, "appId").to_string(),
        app_folder: PathBuf::from(text(input, "appFolder")),
        wrapper: wrapper_of(input),
        ceg_markers: paths_of(input, "cegMarkers"),
    }
}

/// The runner dir a registry entry holds (`<dir>/CrossOver/bin/wine`), or `None`.
pub fn registered_dir(registry: &RunnerRegistry, app_id: &str) -> Option<String> {
    registry.get(app_id).map(|entry| {
        entry
            .settings
            .wine_version
            .bin
            .strip_suffix("/CrossOver/bin/wine")
            .unwrap_or(&entry.settings.wine_version.bin)
            .to_string()
    })
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// The cases the Rust answers differently from on purpose: `(case id, why)` (none).
pub type CaseDeltas = [(&'static str, &'static str)];

fn strip_replies(entries: Vec<Value>) -> Vec<Value> {
    entries
        .into_iter()
        .map(|e| json!({ "channel": e["channel"], "args": e["args"] }))
        .collect()
}

fn differs(here: &str, what: &str, found: &Value, recorded: &Value, out: &mut Vec<String>) {
    if found != recorded {
        out.push(format!(
            "{here}: {what}: the Rust answers {found}, the recording holds {recorded}"
        ));
    }
}

/// The longest any wait in these tests may take. The scripted sub-steps do no work, so only a broken setup reaches it.
pub const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Awaits `future`, or panics naming the step that never ended (99-24: an unbounded wait here once held a whole CI job).
pub async fn bounded<F: std::future::Future>(step: &str, future: F) -> F::Output {
    tokio::time::timeout(WAIT, future)
        .await
        .unwrap_or_else(|_| panic!("{step}: still waiting after {WAIT:?}"))
}

/// Replays one recorded case through the Rust setup. `Ok(steps)` is the number of steps held to their recording; `Err` lists
/// every difference, each naming the case.
pub fn replay_case(case: &Case, deltas: &CaseDeltas) -> Result<usize, Vec<String>> {
    if let Some((_, why)) = deltas.iter().find(|(id, _)| *id == case.id) {
        let _ = why;
        return Ok(0);
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let flights = SetupFlights::new();
    let registry = RunnerRegistry::new();
    let mut failures = Vec::new();
    let mut held = 0;
    for (i, step) in case.steps().iter().enumerate() {
        let here = format!("{} step {i} ({})", case.id, step.op());
        held += 1;
        // A fresh registry of exit work per step: draining it (the check below) cancels its token.
        let shutdown = Shutdown::new();
        replay_step(
            &rt,
            &shutdown,
            &flights,
            &registry,
            step,
            &here,
            &mut failures,
        );
        // Nothing is held once a setup answered.
        if !shutdown.drain(std::time::Duration::ZERO).is_empty() {
            failures.push(format!(
                "{here}: a registrant is still held after the answer"
            ));
        }
        if !flights.in_flight_keys().is_empty() {
            failures.push(format!("{here}: a flight is still in the table"));
        }
    }
    if failures.is_empty() {
        Ok(held)
    } else {
        Err(failures)
    }
}

fn replay_step(
    rt: &tokio::runtime::Runtime,
    shutdown: &Shutdown,
    flights: &SetupFlights,
    registry: &RunnerRegistry,
    step: &Step,
    here: &str,
    failures: &mut Vec<String>,
) {
    let input = step.input();
    let steps = ScriptedSteps::new(&input["script"]);
    let notices = RecordingNotices::default();
    let ctx = DrmSetupCtx {
        steps: &steps,
        notices: &notices,
        runners: registry,
        flights,
        shutdown,
    };
    let answer = match step.op() {
        "drm_launch_setup" => {
            if let Some(seed) = input.get("seedRegistry") {
                match seed.as_str() {
                    Some(dir) => {
                        registry.set(REGISTRY_APP, registry_entry(dir));
                    }
                    None => {
                        registry.clear(REGISTRY_APP);
                    }
                }
            }
            let args = args_of(input);
            let result = rt.block_on(bounded(here, run_setup(&ctx, &args)));
            let setup = result.to_json();
            check_notice(&notices, &args.app_id, &setup, here, failures);
            json!({ "setup": setup, "registryAfter": registered_dir(registry, REGISTRY_APP) })
        }
        "drm_prefetch_downloads" => {
            let input = downloads_input_of(input);
            let result = rt.block_on(bounded(here, ensure_downloads(&ctx, &input)));
            let setup = result.to_json();
            if !notices.notice_lines().is_empty() {
                failures.push(format!("{here}: the prefetch sent a notice"));
            }
            json!({ "setup": setup })
        }
        other => {
            failures.push(format!("{here}: an op the replay does not know: {other}"));
            return;
        }
    };
    differs(here, "the answer", &answer, step.result(), failures);
    differs(
        here,
        "the sub-step calls",
        &Value::Array(steps.calls()),
        &Value::Array(strip_replies(step.rust())),
        failures,
    );
    differs(
        here,
        "the status frames",
        &Value::Array(notices.emits()),
        &Value::Array(step.emits()),
        failures,
    );
}

/// A failed setup sent one `[bridge-notice]` line naming the recorded step and cause; nothing else sent one.
fn check_notice(
    notices: &RecordingNotices,
    app_id: &str,
    setup: &Value,
    here: &str,
    failures: &mut Vec<String>,
) {
    let lines = notices.notice_lines();
    if setup["status"] == "error" {
        let step = DrmStep::from_wire(setup["step"].as_str().unwrap_or_default())
            .expect("a recorded step word");
        let want =
            format_drm_notice_line(app_id, step, setup["cause"].as_str().unwrap_or_default());
        if lines != [want.clone()] {
            failures.push(format!(
                "{here}: the notice: the Rust sent {lines:?}, the failure calls for {want:?}"
            ));
        }
    } else if !lines.is_empty() {
        failures.push(format!("{here}: a setup that did not fail sent {lines:?}"));
    }
}
