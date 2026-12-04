//! Replays `golden/install_flow` (90.1-05, recorded from the TypeScript native install terminal on a
//! real `SteamGame`) against `install.rs`.
//!
//! Three ops:
//! - `install`: `install::install_with` over `Scripted`, comparing every port call and the
//!   `{ result, handoff? }` answer.
//! - `installConcurrent`: two installs of one app (`{ calls, second }`), the second landing during the
//!   first's job (`during-job`, it joins) or right after the first was stopped during its job
//!   (`after-stop-during-job`, it waits out the teardown and runs fresh). Answers `{ results, handoff }`.
//! - `handoffInstall`: `install::handoff_install`, the steam://install route.
//!
//! Where the oracle called `SteamGame.stop()` from inside a scripted reply, the replay calls
//! `install::cancel` at the same point, read from the recording: the entry right before the first
//! `aborted` push is the port call the stop landed in (the client gate, the anonymous target read, or
//! the depot job).
//!
//! Two recorded facts are not compared byte for byte:
//!
//! - The run token of a `steamlib_session_native` push. The TS token is a per-boot counter and every
//!   recorded case ran in a fresh process, so it starts at 1; the Rust counter is process-wide and this
//!   binary runs many cases. The replay's owner port spells each token the Rust sends as its ordinal in
//!   the case (the first run's token is 1, the second's 2), which is what the recording pins: one token
//!   per run, the same on a run's begin, aborted and end.
//! - An error copy recorded with no i18n catalog: the recording's `error` is the lookup key (plus any
//!   suffix the TS appended); the Rust run renders the inline default through an empty `Catalog`. The
//!   replay compares the key and suffix (90.1-11's rule).
//!
//! Unix only, like golden_uninstall: every case is darwin-recorded with `/` paths.
#![cfg(unix)]

mod common;
mod helper_port;

use common::*;
use helper_port::HelperPort;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gamelib_depot::JobHost;
use gamelib_steaminstall::errors::COPIES;
use gamelib_steaminstall::install::{
    cancel, handoff_install, install_with, run_info, HandoffArgs, InstallOpArgs,
};
use gamelib_steaminstall::ports::{Acquired, InstallCm, InstallCtx, JobRunner, LibOwner};
use gamelib_steaminstall::update::UpdateSettings;
use serde_json::{json, Value};

/// The process-wide install registry is keyed by app id and every case installs app 100, so two
/// replays must never overlap.
static SERIAL: Mutex<()> = Mutex::new(());

/// Where the oracle's helper lives in each case's fake HOME.
const HELPER: &str = "GameLib/steam-bridge/gamelib-steam-bridge-helper";

type Namer = Arc<dyn Fn() -> String + Send + Sync>;
type Hook = Box<dyn FnOnce() + Send>;

/// The oracle's `createUuidNamer`, shared by every run of one case: the n-th job is `<UUID-n>`.
fn uuid_namer() -> Namer {
    let next = Mutex::new(0u32);
    Arc::new(move || {
        let mut n = next.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        format!("<UUID-{n}>")
    })
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the oracle's `stop()` landed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StopAt {
    Gate,
    Target,
    Job,
}

/// The port call the first recorded `aborted` push follows.
fn stop_at(step: &Step) -> Option<StopAt> {
    let rust = step.rust();
    let at = rust.iter().position(|e| {
        e["channel"] == "steamlib_session_native" && e["args"][0]["op"] == "aborted"
    })?;
    match rust.get(at.checked_sub(1)?)?["channel"].as_str()? {
        "steamlib_session_native" => Some(StopAt::Gate),
        "steamcm_anon_product_info" => Some(StopAt::Target),
        "depot_job_run" => Some(StopAt::Job),
        _ => None,
    }
}

/// `Scripted`'s owner with each run token spelled as its ordinal in the case.
struct FlowOwner {
    inner: Arc<Scripted>,
    tokens: Mutex<Vec<u64>>,
}

impl LibOwner for FlowOwner {
    fn op(&self, op: &str, mut args: Value) -> Result<Value, String> {
        if op == "steamlib_session_native" {
            if let Some(token) = args["token"].as_u64() {
                let ordinal = {
                    let mut seen = locked(&self.tokens);
                    match seen.iter().position(|t| *t == token) {
                        Some(i) => i + 1,
                        None => {
                            seen.push(token);
                            seen.len()
                        }
                    }
                };
                args["token"] = json!(ordinal);
            }
        }
        self.inner.op(op, args)
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        self.inner.entry(app_id)
    }
}

/// `Scripted`'s CM, stopping the run inside the client gate or the anonymous target read.
struct FlowCm {
    inner: Arc<Scripted>,
    app_id: String,
    stop: Option<StopAt>,
}

impl FlowCm {
    fn stop_if(&self, here: StopAt) {
        if self.stop == Some(here) {
            assert!(cancel(&self.app_id), "a run is in flight to stop");
        }
    }
}

impl InstallCm for FlowCm {
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
        self.inner.acquire(reason, app_name)
    }
    fn acquire_open(&self, reason: &str) -> Option<u32> {
        self.inner.acquire_open(reason)
    }
    fn release(&self, lease_id: u32) {
        self.inner.release(lease_id)
    }
    fn licenses(&self, lease_id: u32) -> Result<Value, String> {
        self.inner.licenses(lease_id)
    }
    fn product_info(
        &self,
        lease_id: u32,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.inner
            .product_info(lease_id, apps, packages, incl_tokens, timeout)
    }
    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String> {
        self.inner.depot_key(lease_id, app_id, depot_id)
    }
    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String> {
        self.inner
            .manifest_request_code(lease_id, app_id, depot_id, manifest_id, branch)
    }
    fn content_servers(&self, lease_id: u32, app_id: Option<u32>) -> Result<Value, String> {
        self.inner.content_servers(lease_id, app_id)
    }
    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        let reply = self
            .inner
            .anon_product_info(apps, packages, incl_tokens, timeout);
        self.stop_if(StopAt::Target);
        reply
    }
    fn ensure_client_ready(&self, app_id: &str) -> Value {
        let reply = self.inner.ensure_client_ready(app_id);
        self.stop_if(StopAt::Gate);
        reply
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        self.inner.persisted_steam_id64()
    }
}

/// `Scripted`'s job runner, with what happened around the first job: `before` runs as it starts,
/// `after` as it answers.
struct FlowJobs {
    inner: Arc<Scripted>,
    before: Mutex<Option<Hook>>,
    after: Mutex<Option<Hook>>,
}

impl JobRunner for FlowJobs {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String> {
        if let Some(hook) = locked(&self.before).take() {
            hook();
        }
        let reply = JobRunner::run(&*self.inner, op, request, host);
        if let Some(hook) = locked(&self.after).take() {
            hook();
        }
        reply
    }

    fn cancel(&self, job_id: &str) -> bool {
        JobRunner::cancel(&*self.inner, job_id)
    }
}

/// The settings the shell reads: `defaultSteamPath` from the seed, and the oracle's Steam bottle.
fn settings_for(case: &Case, home: &FakeHome) -> UpdateSettings {
    let default_steam_path = case
        .seed_config()
        .and_then(|c| c["defaultSteamPath"].as_str())
        .map(|p| home.expand_text(p))
        .unwrap_or_default();
    UpdateSettings {
        default_steam_path,
        steam_bottle: Some("GameLibSteam".to_string()),
    }
}

/// The copy `recorded` names when it was recorded with no catalog: its default, and the suffix.
fn keyed(recorded: &str) -> Option<(&'static str, &str)> {
    COPIES
        .iter()
        .find_map(|c| Some((c.default, recorded.strip_prefix(c.key)?)))
}

/// Checks a Rust `InstallResult` error against the recorded one and, when it is the rendered copy of the
/// recorded key, writes the recorded spelling back so the rest compares byte for byte.
fn rekey(recorded: &Value, got: &mut Value) -> Result<(), String> {
    let (Some(want), Some(have)) = (recorded["error"].as_str(), got["error"].as_str()) else {
        return Ok(());
    };
    if let Some((default, suffix)) = keyed(want) {
        let rendered = format!("{default}{suffix}");
        if have != rendered {
            return Err(format!(
                "rust error {have:?} is not the rendered copy {rendered:?} of {want:?}"
            ));
        }
        got["error"] = json!(want);
    }
    Ok(())
}

fn op_args(home: &FakeHome, input: &Value) -> Result<InstallOpArgs, String> {
    InstallOpArgs::decode(&home.expand(input)).map_err(|e| format!("input does not decode: {e}"))
}

/// One case's world: the ctx (every port `Scripted`, the owner spelling tokens by ordinal, the CM and
/// the jobs stopping where the oracle stopped) and the job wrapper, for hooks.
struct Flow {
    ctx: InstallCtx,
    jobs: Arc<FlowJobs>,
    helper: Arc<HelperPort>,
}

fn flow(case: &Case, step: &Step, scripted: &Arc<Scripted>, home: &FakeHome) -> Flow {
    let mut ctx = build_ctx(case, scripted, home);
    let app_id = step.input()["appId"]
        .as_str()
        .or_else(|| step.input()["calls"][0]["appId"].as_str())
        .unwrap_or_default()
        .to_string();
    ctx.owner = Arc::new(FlowOwner {
        inner: scripted.clone(),
        tokens: Mutex::new(Vec::new()),
    });
    ctx.cm = Arc::new(FlowCm {
        inner: scripted.clone(),
        app_id,
        stop: stop_at(step),
    });
    let jobs = Arc::new(FlowJobs {
        inner: scripted.clone(),
        before: Mutex::new(None),
        after: Mutex::new(None),
    });
    ctx.jobs = jobs.clone();
    let helper = HelperPort::new(scripted.clone(), home, HELPER);
    helper.begin(step);
    ctx.helper = helper.clone();
    Flow { ctx, jobs, helper }
}

fn wait_until(what: &str, cond: impl Fn() -> bool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

fn run_install(
    flow: &Flow,
    settings: &UpdateSettings,
    home: &FakeHome,
    step: &Step,
) -> Result<Value, String> {
    let args = op_args(home, step.input())?;
    let app_id = args.app_id.clone();
    if stop_at(step) == Some(StopAt::Job) {
        *locked(&flow.jobs.after) = Some(Box::new(move || {
            assert!(cancel(&app_id), "a run is in flight to stop");
        }));
    }
    let namer = uuid_namer();
    let mut got = home.normalise(&install_with(&flow.ctx, settings, &args, &*namer));
    rekey(&step.result()["result"], &mut got["result"])?;
    Ok(got)
}

fn run_concurrent(
    flow: &Flow,
    settings: &UpdateSettings,
    home: &FakeHome,
    step: &Step,
) -> Result<Value, String> {
    let input = step.input();
    let first = op_args(home, &input["calls"][0])?;
    let second = op_args(home, &input["calls"][1])?;
    let app_id = first.app_id.clone();
    let namer = uuid_namer();
    let second_run: Arc<Mutex<Option<JoinHandle<Value>>>> = Arc::new(Mutex::new(None));
    let spawn_second = {
        let ctx = flow.ctx.clone();
        let settings = settings.clone();
        let namer = namer.clone();
        let slot = second_run.clone();
        move || {
            let handle =
                std::thread::spawn(move || install_with(&ctx, &settings, &second, &*namer));
            *locked(&slot) = Some(handle);
        }
    };
    match input["second"].as_str() {
        Some("during-job") => {
            // The second call lands while the first's job runs, and joins it.
            let app_id = app_id.clone();
            *locked(&flow.jobs.before) = Some(Box::new(move || {
                spawn_second();
                wait_until("the second call to join the live run", || {
                    run_info(&app_id).is_some_and(|i| i.joiners == 1)
                })
                .expect("the second call joins");
            }));
        }
        Some("after-stop-during-job") => {
            // stop() lands during the first's job, then the second call arrives during the teardown.
            let app_id = app_id.clone();
            *locked(&flow.jobs.after) = Some(Box::new(move || {
                assert!(cancel(&app_id), "a run is in flight to stop");
                spawn_second();
            }));
        }
        other => return Err(format!("unknown second-call timing {other:?}")),
    }
    let a = install_with(&flow.ctx, settings, &first, &*namer);
    let handle = locked(&second_run)
        .take()
        .ok_or("the second call never started")?;
    let b = handle.join().map_err(|_| "the second call panicked")?;
    let recorded = &step.result()["results"];
    let mut results = Vec::new();
    for (i, answer) in [a.clone(), b.clone()].iter().enumerate() {
        let mut got = home.normalise(&answer["result"]);
        rekey(&recorded[i], &mut got)?;
        results.push(got);
    }
    let handoff = [&a, &b]
        .into_iter()
        .find_map(|answer| answer.get("handoff").cloned())
        .map(|h| home.normalise(&h));
    let mut got = json!({ "results": results });
    if let Some(handoff) = handoff {
        got["handoff"] = handoff;
    }
    Ok(got)
}

fn run_handoff(
    flow: &Flow,
    settings: &UpdateSettings,
    home: &FakeHome,
    step: &Step,
) -> Result<Value, String> {
    let args = HandoffArgs::decode(step.input()).map_err(|e| format!("input: {e}"))?;
    let mut got = home.normalise(&handoff_install(&flow.ctx, settings, &args));
    rekey(&step.result()["result"], &mut got["result"])?;
    Ok(got)
}

fn replay(case: &Case) -> Vec<String> {
    let _serial = locked(&SERIAL);
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let settings = settings_for(case, &home);
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let flow = flow(case, step, &scripted, &home);
        scripted.begin(step);
        let got = match step.op() {
            "install" => run_install(&flow, &settings, &home, step),
            "installConcurrent" => run_concurrent(&flow, &settings, &home, step),
            "handoffInstall" => run_handoff(&flow, &settings, &home, step),
            other => Err(format!("unknown op {other}")),
        };
        match got {
            Ok(got) if &got == step.result() => {}
            Ok(got) => problems.push(format!(
                "step {i} {}: result differs\n  recorded {}\n  rust     {}",
                step.op(),
                step.result(),
                got
            )),
            Err(e) => problems.push(format!("step {i} {}: {e}", step.op())),
        }
        if let Err(p) = scripted.finish() {
            problems.extend(p.into_iter().map(|p| format!("step {i}: {p}")));
        }
        drop(flow.helper);
    }
    problems
}

#[test]
fn the_native_ok_handoff_tracer_installs_what_the_typescript_installed() {
    let (cases, _) = load_family("install_flow").expect("golden/install_flow loads");
    let case = cases
        .iter()
        .find(|c| c.id == "install_flow--native-ok-handoff")
        .expect("the tracer case is recorded");
    // The order Pitfall 3 pins: the target read, then markStarted, then the job.
    let rust = case.steps()[0].rust();
    let at = |channel: &str, op: Option<&str>| {
        rust.iter()
            .position(|e| e["channel"] == channel && op.is_none_or(|op| e["args"][0]["op"] == op))
    };
    let target = at("steamcm_anon_product_info", None).expect("the target read");
    let mark = at("steamlib_resume", Some("markStarted")).expect("markStarted");
    let job = at("depot_job_run", None).expect("the job");
    assert!(
        target < mark && mark < job,
        "target {target}, markStarted {mark}, job {job}"
    );
    assert!(case.steps()[0].result()["handoff"].is_object());

    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_install_flow_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("install_flow").expect("golden/install_flow loads");
    let mut failed = Vec::new();
    for case in &cases {
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(cases.len() >= manifest.floor);
    report("install_flow", cases.len(), manifest.floor);
}

#[test]
fn a_target_override_outside_a_gamelib_bottle_is_refused_before_any_port_call() {
    let (cases, _) = load_family("install_flow").expect("golden/install_flow loads");
    let case = cases
        .iter()
        .find(|c| c.id == "install_flow--bottle-target")
        .expect("the bottle case is recorded");
    let _serial = locked(&SERIAL);
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let step = &case.steps()[0];
    let flow = flow(case, step, &scripted, &home);
    let settings = settings_for(case, &home);
    // Nothing is loaded for the step: any port call is an unrecorded one.
    for bad in [
        "<HOME>/Library/Application Support/Steam/steamapps/../../..",
        "<HOME>/elsewhere/steamapps",
        "relative/steamapps",
    ] {
        let mut input = step.input().clone();
        input["targetSteamappsDirOverride"] = json!(bad);
        let args = op_args(&home, &input).expect("decodes");
        let got = install_with(&flow.ctx, &settings, &args, &*uuid_namer());
        assert_eq!(got["result"]["status"], "error", "{bad}: {got}");
        assert_eq!(
            got["result"]["error"],
            json!(keyed("steam.download.error.unsafePath").unwrap().0),
            "{bad}"
        );
    }
    assert!(scripted.problems().is_empty(), "{:?}", scripted.problems());
}

#[test]
fn a_malformed_install_payload_is_invalid_args() {
    for bad in [
        json!({ "appId": "100", "os": "macos", "installArgs": {}, "extra": 1 }),
        json!({ "appId": "100", "os": "amiga", "installArgs": {} }),
        json!({ "appId": 100, "os": "macos", "installArgs": {} }),
        json!({ "appId": "100", "os": "macos", "pollerSource": "tent", "installArgs": {} }),
    ] {
        assert_eq!(
            InstallOpArgs::decode(&bad),
            Err("invalid-args".to_string()),
            "{bad}"
        );
    }
    assert!(HandoffArgs::decode(&json!({ "appId": "100", "nope": true })).is_err());
}
