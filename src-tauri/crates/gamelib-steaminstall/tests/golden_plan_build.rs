//! Replays `golden/plan_build` (90.1-04, recorded from the TypeScript depot plan over a scripted CM)
//! against `plan.rs`.
//!
//! The `planBuild` step is the CM half of `downloadSteamDepotsRust` up to the job, composed here from
//! the public pieces in the order the oracle composed the TS ones: `assert_numeric_app_id`, the abort
//! check, the `user-install` lease, the abort check, `build_depot_refs`, the content servers when a
//! depot was kept, the abort check, and the lease release on every exit. The result is
//! `{ refs, hosts }` (keys as the recorded synthetic values) or the thrown error.
//!
//! What the TypeScript recorded is answered by `Scripted`. Two adaptations sit in front of it:
//! - a hung PICS read (a recorded entry with neither `reply` nor `reject`, the oracle's `HANG`) answers
//!   the port's `TIMEOUT`, which is what the production port answers when its bound passes;
//! - an abort the oracle injected with a hook (`onAcquire`, `onDepotKey`, `onBackoff`) is injected
//!   here at the same point, by the case id, since a hook is case code and not in the recording.

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_steaminstall::plan::{
    self, build_depot_refs, check_aborted, get_content_server_hosts, prescreen_bridge_depots,
    CancelToken, PlanError, PlanLease, PlanOpts, PLAN_BUILD_RETRY_DELAY_MS,
};
use gamelib_steaminstall::ports::{Acquired, InstallCm, InstallCtx, Sleeper, TIMEOUT};
use serde_json::{json, Value};

/// Where the oracle injected an abort (`steamInstallPlanBuild.oracle.test.ts`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hook {
    None,
    /// `onAcquire`: while the lease is being taken.
    OnAcquire,
    /// `onDepotKey`: during this depot's key read.
    OnDepotKey(u32),
    /// `onBackoff`: when the retry pause starts.
    OnBackoff,
}

fn hook_for(case_id: &str) -> Hook {
    match case_id {
        "plan_build--abort-before-product-info" => Hook::OnAcquire,
        "plan_build--abort-between-depot-keys" => Hook::OnDepotKey(101),
        "plan_build--abort-during-backoff" => Hook::OnBackoff,
        _ => Hook::None,
    }
}

/// `Scripted`'s CM with the hang and the abort hooks in front.
struct TestCm {
    inner: Arc<Scripted>,
    hook: Hook,
    cancel: CancelToken,
}

impl InstallCm for TestCm {
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
        let out = self.inner.acquire(reason, app_name);
        if self.hook == Hook::OnAcquire {
            self.cancel.cancel();
        }
        out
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
        match self
            .inner
            .product_info(lease_id, apps, packages, incl_tokens, timeout)
        {
            // The recorded HANG: what the bounded production read answers.
            Ok(Value::Null) if timeout.is_some() => Err(TIMEOUT.to_string()),
            other => other,
        }
    }
    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String> {
        let out = self.inner.depot_key(lease_id, app_id, depot_id);
        if self.hook == Hook::OnDepotKey(depot_id) {
            self.cancel.cancel();
        }
        out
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
        self.inner
            .anon_product_info(apps, packages, incl_tokens, timeout)
    }
    fn ensure_client_ready(&self, app_id: &str) -> Value {
        self.inner.ensure_client_ready(app_id)
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        self.inner.persisted_steam_id64()
    }
}

/// `Scripted`'s sleeper (it records each pause and advances the clock) with the `onBackoff` hook.
struct TestSleeper {
    inner: Arc<Scripted>,
    hook: Hook,
    cancel: CancelToken,
}

impl Sleeper for TestSleeper {
    fn sleep(&self, duration: Duration) {
        if self.hook == Hook::OnBackoff {
            self.cancel.cancel();
        }
        self.inner.sleep(duration);
    }
}

/// One case's ports, profile and cancel token.
struct Run {
    home: FakeHome,
    scripted: Arc<Scripted>,
    ctx: InstallCtx,
    cancel: CancelToken,
}

fn run_for(case: &Case) -> Run {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let cancel = CancelToken::new();
    let hook = hook_for(&case.id);
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.cm = Arc::new(TestCm {
        inner: scripted.clone(),
        hook,
        cancel: cancel.clone(),
    });
    ctx.sleeper = Arc::new(TestSleeper {
        inner: scripted.clone(),
        hook,
        cancel: cancel.clone(),
    });
    Run {
        home,
        scripted,
        ctx,
        cancel,
    }
}

/// The oracle's `depotOptions`: the steamapps dir and Steam root under the profile, `Oracle Game`.
fn plan_opts(home: &FakeHome, input: &Value) -> PlanOpts {
    let steam_root: PathBuf = ["Library", "Application Support", "Steam"]
        .iter()
        .fold(home.path().to_path_buf(), |p, part| p.join(part));
    let strings = |key: &str| {
        input[key].as_array().map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
    };
    PlanOpts {
        os: input["os"].as_str().unwrap_or_default().to_string(),
        language: input["language"].as_str().map(str::to_string),
        branch: input["branch"].as_str().map(str::to_string),
        target_steamapps_dir: steam_root.join("steamapps"),
        installdir: input["installdir"]
            .as_str()
            .unwrap_or("Oracle Game")
            .to_string(),
        default_steam_path: Some(steam_root.to_string_lossy().into_owned()),
        old_gid_by_depot: input["oldGidByDepot"].as_array().map(|pairs| {
            pairs
                .iter()
                .map(|p| {
                    (
                        p[0].as_str().unwrap_or_default().to_string(),
                        p[1].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        }),
        installed_depot_ids: strings("installedDepotIds"),
        chosen_opt_in_dlc: strings("chosenOptInDlc"),
    }
}

/// The oracle's `stepPlanBuild`.
fn plan_build(run: &Run, input: &Value) -> Value {
    let ctx = &run.ctx;
    let cancel = &run.cancel;
    let app_id = input["appId"].as_str().unwrap_or_default();
    let opts = plan_opts(&run.home, &input["opts"]);
    let lease: Mutex<Option<u32>> = Mutex::new(None);
    let out = (|| -> Result<Value, PlanError> {
        plan::assert_numeric_app_id(app_id)?;
        check_aborted(cancel)?;
        let acquired = ctx.cm.acquire("user-install", Some(app_id));
        let granted = PlanLease::from_acquired(&acquired);
        if let Some(l) = &granted {
            *lease.lock().unwrap() = Some(l.lease_id);
        }
        check_aborted(cancel)?;
        let granted = match (granted, &acquired) {
            (Some(l), _) => l,
            (None, Acquired::Refused { refusal }) => {
                return Err(plan::refused_error(app_id, refusal))
            }
            (None, _) => unreachable!("a granted acquire always has a lease"),
        };
        let refs = build_depot_refs(ctx, &granted, app_id, &opts, cancel)?;
        if refs.depots.is_empty() {
            return Ok(json!({ "refs": refs.to_value(), "hosts": null }));
        }
        let hosts = get_content_server_hosts(ctx, granted.lease_id, app_id.parse().unwrap())?;
        check_aborted(cancel)?;
        Ok(json!({ "refs": refs.to_value(), "hosts": hosts.to_value() }))
    })();
    if let Some(id) = lease.lock().unwrap().take() {
        ctx.cm.release(id);
    }
    out.unwrap_or_else(|e| e.to_value())
}

/// The oracle's `createUuidNamer`: the n-th id a case asks for is `<UUID-n>`.
fn uuid_namer() -> impl Fn() -> String {
    let next = Mutex::new(0u32);
    move || {
        let mut n = next.lock().unwrap();
        *n += 1;
        format!("<UUID-{n}>")
    }
}

/// The retry pauses went through the `Sleeper` port: the recorded clock (`atMs`) advanced by 500 ms per
/// pause. Two recorded clocks are not pause counts and are skipped: `fail-fast-timeout` (the 25 s PICS
/// bound) and `abort-during-backoff` (the TS pause the abort cut short advanced no time; the Rust pause
/// was taken through the port and the abort honoured as it ended).
fn check_pauses(case: &Case, step: &Step, sleeps: &[Duration], problems: &mut Vec<String>) {
    if matches!(
        case.id.as_str(),
        "plan_build--fail-fast-timeout" | "plan_build--abort-during-backoff"
    ) {
        return;
    }
    let pause = Duration::from_millis(PLAN_BUILD_RETRY_DELAY_MS);
    let total: u64 = sleeps.len() as u64 * PLAN_BUILD_RETRY_DELAY_MS;
    if sleeps.iter().any(|s| *s != pause) || total != step.at_ms() {
        problems.push(format!(
            "{}: pauses {sleeps:?} do not add up to the recorded atMs {}",
            step.op(),
            step.at_ms()
        ));
    }
}

/// Runs every step of `case`, comparing each result and every port call; returns the problems.
fn replay(case: &Case) -> Vec<String> {
    let run = run_for(case);
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        run.scripted.begin(step);
        let input = run.home.expand(step.input());
        let got = match step.op() {
            "planBuild" => plan_build(&run, &input),
            "prescreen" => {
                let opts = plan_opts(&run.home, &input["opts"]);
                let app_id = input["appId"].as_str().unwrap_or_default();
                json!(
                    prescreen_bridge_depots(&run.ctx, app_id, &opts, &run.cancel, &uuid_namer())
                        .as_str()
                )
            }
            other => {
                problems.push(format!("step {i}: unknown op {other}"));
                continue;
            }
        };
        let got = run.home.normalise(&got);
        check_pauses(case, step, &run.scripted.sleeps(), &mut problems);
        if &got != step.result() {
            problems.push(format!(
                "step {i} {}: result differs\n  recorded {}\n  rust     {}",
                step.op(),
                step.result(),
                got
            ));
        }
        if let Err(p) = run.scripted.finish() {
            problems.extend(p.into_iter().map(|p| format!("step {i}: {p}")));
        }
    }
    problems
}

fn case(id: &str) -> Case {
    let (cases, _) = load_family("plan_build").expect("golden/plan_build loads");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("{id} is recorded"))
}

#[test]
fn the_single_depot_tracer_case_builds_what_the_typescript_built() {
    let problems = replay(&case("plan_build--single-depot-ok"));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn all_three_attempts_failing_pauses_exactly_twice_for_500_ms() {
    let case = case("plan_build--retry-all-three-fail");
    let run = run_for(&case);
    let step = &case.steps()[0];
    run.scripted.begin(step);
    let got = plan_build(&run, &run.home.expand(step.input()));
    assert_eq!(&got, step.result());
    assert_eq!(
        run.scripted.sleeps(),
        vec![Duration::from_millis(500), Duration::from_millis(500)]
    );
    assert!(run.scripted.finish().is_ok());
}

#[test]
fn every_plan_build_case_builds_what_the_typescript_built() {
    let (cases, manifest) = load_family("plan_build").expect("golden/plan_build loads");
    let mut failed = Vec::new();
    for case in &cases {
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(cases.len() >= manifest.floor);
    report("plan_build", cases.len(), manifest.floor);
}
