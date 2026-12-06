//! Replays `golden/resume_cancel` (90.1-05, recorded from the TypeScript startup resume, cancel-delete
//! and queue-head revalidation on a real `SteamGame`) against `resume.rs`, `cancel_delete.rs` and
//! `queue_head.rs`.
//!
//! The replay dispatches on each step's `op`:
//! - `resumeInterruptedSteamInstall`: `resume::resume_interrupted_install_with`, answering `null`.
//! - `getSteamResumeBreadcrumbAppIds`: `resume::resume_breadcrumb_app_ids`.
//! - `deleteCancelledSteamInstall`: `cancel_delete::delete_cancelled_install`, with the known installs
//!   and protected roots the shell would send for the case (the seeded library's installs, no other
//!   store's, no extra protected root).
//! - `steamQueueHeadAlreadyInstalled`: `queue_head::queue_head_already_installed`.
//!
//! Every port call is compared through `Scripted`; the files the step removed and created are read
//! from the fake HOME before and after it and compared with the recording's `files`.
//!
//! One call is not in the recording: `safety_remove_tree`. The TS deleted the partial with `rmSync`
//! after its own check; the Rust deletes through the guard (T-90.1-44), which re-checks every target.
//! The replay's safety port answers that one op with the real gamelib-safety against the fake HOME,
//! so the deletion's effect is the recording's `files.removed`, and a refusal must make no such call.
//!
//! Unix only, like golden_install_flow: every case is darwin-recorded with `/` paths.
#![cfg(unix)]

mod common;

use common::*;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_steaminstall::cancel_delete::{delete_cancelled_install, CancelDeleteArgs};
use gamelib_steaminstall::ports::{LibOwner, SafetyOps};
use gamelib_steaminstall::queue_head::{queue_head_already_installed, QueueHeadArgs};
use gamelib_steaminstall::resume::{
    resume_breadcrumb_app_ids, resume_interrupted_install_with, ResumeArgs,
};
use gamelib_steaminstall::update::UpdateSettings;
use serde_json::{json, Value};

/// CR-01: a cancel-delete reserves its app in the process-wide install registry for its whole run,
/// and a second delete of the same app waits that reservation out (refusing once the fake clock says
/// 60 s passed). Every case here is app 100 and the test functions run in parallel, so the deletes
/// are serialised: the recordings are of one delete at a time.
static DELETE_SERIAL: Mutex<()> = Mutex::new(());

fn delete_serially(
    ctx: &gamelib_steaminstall::ports::InstallCtx,
    settings: &UpdateSettings,
    args: &CancelDeleteArgs,
) -> Value {
    let _one = DELETE_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    delete_cancelled_install(ctx, settings, args)
}

/// The oracle's `createUuidNamer`: the n-th job of a case is `<UUID-n>`.
fn uuid_namer() -> impl Fn() -> String {
    let next = Mutex::new(0u32);
    move || {
        let mut n = next.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        format!("<UUID-{n}>")
    }
}

/// `Scripted`'s owner, with the library's app ids in the seed's order (`Scripted` answers none).
struct SeedOwner {
    inner: Arc<Scripted>,
    ids: Vec<String>,
}

impl LibOwner for SeedOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        LibOwner::op(&*self.inner, op, args)
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        self.inner.entry(app_id)
    }
    fn app_ids(&self) -> Vec<String> {
        self.ids.clone()
    }
}

fn seed_ids(case: &Case) -> Vec<String> {
    match case.seed_library() {
        Some(Value::Object(by_id)) => by_id.keys().cloned().collect(),
        Some(Value::Array(entries)) => entries
            .iter()
            .filter_map(|e| e["app_name"].as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// `Scripted`'s safety port, with `safety_remove_tree` run by the real guard and counted.
struct GuardedSafety {
    inner: Arc<Scripted>,
    removals: Mutex<Vec<Value>>,
}

impl SafetyOps for GuardedSafety {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "safety_remove_tree" {
            self.removals
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(args.clone());
            return gamelib_safety::dispatch(op, &[args]);
        }
        SafetyOps::op(&*self.inner, op, args)
    }
}

/// `collectKnownInstalls` over the seeded Steam library, with titles: an installed entry's
/// `install_path`, and (IN-04) an in-progress native install's breadcrumb folder, or a pending
/// entry's `install_path`. The shell sends this list; the op drops its own key.
fn known_installs(case: &Case, home: &FakeHome) -> Vec<Value> {
    let Some(Value::Object(by_id)) = case.seed_library().map(|l| home.expand(l)) else {
        return Vec::new();
    };
    let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    by_id
        .iter()
        .filter_map(|(app_id, game)| {
            let install = &game["install"];
            let path = if game["is_installed"] == json!(true) {
                text(&install["install_path"])
            } else if let (Some(target), Some(dir)) = (
                text(&install["steamResumeTargetSteamappsDir"]),
                text(&install["steamResumeInstalldir"]),
            ) {
                Some(format!("{target}/common/{dir}"))
            } else if install["steamResumePending"] == json!(true) {
                text(&install["install_path"])
            } else {
                None
            }?;
            Some(json!({ "key": format!("steam:{app_id}"), "path": path, "title": game["title"] }))
        })
        .collect()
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

/// Every file under `root`, `root`-relative with `/` separators.
fn files_under(root: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(root, &path, out),
                Ok(_) => {
                    if let Ok(rel) = path.strip_prefix(root) {
                        out.insert(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
                Err(_) => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

/// The recorded `files.created` / `files.removed` as a set of `<HOME>`-relative paths.
fn recorded_set(list: Vec<Value>) -> BTreeSet<String> {
    let prefix = format!("{HOME_TOKEN}/");
    list.iter()
        .filter_map(|v| v.as_str())
        .map(|p| p.strip_prefix(&prefix).unwrap_or(p).to_string())
        .collect()
}

fn run_step(
    case: &Case,
    step: &Step,
    scripted: &Arc<Scripted>,
    home: &FakeHome,
    safety: &Arc<GuardedSafety>,
) -> Result<Value, String> {
    let mut ctx = build_ctx(case, scripted, home);
    ctx.owner = Arc::new(SeedOwner {
        inner: scripted.clone(),
        ids: seed_ids(case),
    });
    ctx.safety = safety.clone();
    let settings = settings_for(case, home);
    match step.op() {
        "resumeInterruptedSteamInstall" => {
            let args = ResumeArgs::decode(step.input()).map_err(|e| format!("input: {e}"))?;
            let namer = uuid_namer();
            Ok(home.normalise(&resume_interrupted_install_with(
                &ctx, &settings, &args, &namer,
            )))
        }
        "getSteamResumeBreadcrumbAppIds" => Ok(json!(resume_breadcrumb_app_ids(&ctx))),
        "deleteCancelledSteamInstall" => {
            let mut input = step.input().clone();
            input["knownInstalls"] = json!(known_installs(case, home));
            let args = CancelDeleteArgs::decode(&input).map_err(|e| format!("input: {e}"))?;
            let got = delete_serially(&ctx, &settings, &args);
            let removals = safety.removals.lock().unwrap_or_else(|e| e.into_inner());
            if got["status"] == "refused" && !removals.is_empty() {
                return Err(format!(
                    "a refusal ({}) asked the guard to delete",
                    got["reason"]
                ));
            }
            Ok(got)
        }
        "steamQueueHeadAlreadyInstalled" => {
            let args = QueueHeadArgs::decode(&home.expand(step.input()))
                .map_err(|e| format!("input: {e}"))?;
            Ok(queue_head_already_installed(&ctx, &settings, &args))
        }
        other => Err(format!("unknown op {other}")),
    }
}

fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        scripted.begin(step);
        let safety = Arc::new(GuardedSafety {
            inner: scripted.clone(),
            removals: Mutex::new(Vec::new()),
        });
        let before = files_under(home.path());
        match run_step(case, step, &scripted, &home, &safety) {
            Ok(got) if &got == step.result() => {}
            Ok(got) => problems.push(format!(
                "step {i} {}: result differs\n  recorded {}\n  rust     {}",
                step.op(),
                step.result(),
                got
            )),
            Err(e) => problems.push(format!("step {i} {}: {e}", step.op())),
        }
        let after = files_under(home.path());
        let removed: BTreeSet<String> = before.difference(&after).cloned().collect();
        let created: BTreeSet<String> = after.difference(&before).cloned().collect();
        let want_removed = recorded_set(step.files_removed());
        let want_created = recorded_set(step.files_created());
        if removed != want_removed {
            problems.push(format!(
                "step {i}: files removed {removed:?}, recorded {want_removed:?}"
            ));
        }
        if created != want_created {
            problems.push(format!(
                "step {i}: files created {created:?}, recorded {want_created:?}"
            ));
        }
        if let Err(p) = scripted.finish() {
            problems.extend(p.into_iter().map(|p| format!("step {i}: {p}")));
        }
    }
    problems
}

fn case<'a>(cases: &'a [Case], id: &str) -> &'a Case {
    cases
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("{id} is recorded"))
}

#[test]
fn the_resumable_target_tracer_verifies_and_finalizes_without_a_download() {
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let case = case(&cases, "resume_cancel--resume-verify-and-finalize");
    // Pitfall 4: one job, verify_only, never a download.
    let jobs: Vec<Value> = case.steps()[0]
        .rust()
        .into_iter()
        .filter(|e| e["channel"] == "depot_job_run")
        .collect();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0]["args"][0]["mode"], "verify_only");

    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_resume_case_does_what_the_typescript_did() {
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let mut failed = Vec::new();
    let mut compared = 0;
    for case in cases.iter().filter(|c| {
        c.steps().iter().all(|s| {
            matches!(
                s.op(),
                "resumeInterruptedSteamInstall" | "getSteamResumeBreadcrumbAppIds"
            )
        })
    }) {
        compared += 1;
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert_eq!(compared, 6, "five resume cases and the breadcrumb listing");
}

#[test]
fn every_cancel_delete_case_does_what_the_typescript_did() {
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let mut failed = Vec::new();
    let mut compared = 0;
    let mut refusals = 0;
    for case in cases.iter().filter(|c| {
        c.steps()
            .iter()
            .all(|s| s.op() == "deleteCancelledSteamInstall")
    }) {
        compared += 1;
        let refused = case
            .steps()
            .iter()
            .any(|s| s.result()["status"] == "refused");
        if refused {
            refusals += 1;
            // Pitfall 5: a refusal is recorded keeping every seeded file.
            assert!(
                case.steps().iter().all(|s| s.files_removed().is_empty()),
                "{} removes files",
                case.id
            );
        }
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert_eq!(compared, 20, "two deletes and eighteen refusals");
    assert_eq!(refusals, 18);
}

/// 90.3 (todo 8, T-75-55 tightened): a conflict scan that cannot run refuses the whole delete before
/// anything is removed, so the manifest, its `.tmp`, the breadcrumb and the partial tree all stay and the
/// partial install stays resumable and visible.
#[test]
fn a_failed_conflict_scan_refuses_the_whole_delete_and_keeps_the_breadcrumb() {
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let case = case(
        &cases,
        "resume_cancel--cancel-delete-conflict-check-failed-keeps-tree",
    );
    let step = &case.steps()[0];
    assert_eq!(
        step.result(),
        &json!({ "status": "refused", "reason": "conflict check failed" })
    );
    assert!(step.files_removed().is_empty(), "nothing is removed");
    assert!(
        step.rust()
            .iter()
            .all(|c| c["channel"] != "steamlib_resume"),
        "the breadcrumb is not cleared"
    );
    assert!(step.emits().is_empty(), "no progress frame is sent");

    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_queue_head_case_does_what_the_typescript_did() {
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let mut failed = Vec::new();
    let mut answers = Vec::new();
    for case in cases.iter().filter(|c| {
        c.steps()
            .iter()
            .all(|s| s.op() == "steamQueueHeadAlreadyInstalled")
    }) {
        answers.push(case.steps()[0].result().clone());
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    // true, false and the unreadable-manifest answer (false) are each recorded.
    assert_eq!(answers.len(), 6);
    assert!(answers.contains(&json!(true)) && answers.contains(&json!(false)));
}

#[test]
fn every_resume_cancel_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let mut failed = Vec::new();
    for case in &cases {
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(cases.len() >= manifest.floor);
    report("resume_cancel", cases.len(), manifest.floor);
}

#[test]
fn a_malformed_payload_is_invalid_args() {
    assert!(ResumeArgs::decode(&json!({ "appId": "100", "extra": 1 })).is_err());
    assert!(ResumeArgs::decode(&json!({ "appId": 100 })).is_err());
    assert!(CancelDeleteArgs::decode(&json!({ "appId": "100", "nope": true })).is_err());
    assert!(QueueHeadArgs::decode(&json!({ "appId": "100", "params": {}, "x": 1 })).is_err());
    // The queue's whole InstallArgs object rides in params.
    assert!(QueueHeadArgs::decode(
        &json!({ "appId": "100", "params": { "platformToInstall": "Mac" } })
    )
    .is_ok());
}

#[test]
fn a_cancel_delete_with_unreadable_known_installs_refuses_and_keeps_the_tree() {
    // `knownInstalls: None` is "could not be read": the guard must answer unknown, never "none".
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let case = case(&cases, "resume_cancel--cancel-delete-partial");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let step = &case.steps()[0];
    let mut ctx = build_ctx(case, &scripted, &home);
    struct RealSafety;
    impl SafetyOps for RealSafety {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            gamelib_safety::dispatch(op, &[args])
        }
    }
    ctx.safety = Arc::new(RealSafety);
    struct Scan;
    impl gamelib_steaminstall::ports::PollOps for Scan {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Ok(json!([]))
        }
    }
    ctx.poll = Arc::new(Scan);
    let settings = settings_for(case, &home);
    let before = files_under(home.path());
    let args = CancelDeleteArgs::decode(step.input()).expect("decodes");
    let got = delete_serially(&ctx, &settings, &args);
    assert_eq!(
        got,
        json!({ "status": "refused", "reason": "safety check answered unknown: known-installs-unreadable" })
    );
    assert_eq!(files_under(home.path()), before);
}

#[test]
fn an_installed_manifest_under_an_unregistered_path_never_drops_the_head() {
    // The recorded unregistered-path case has no manifest there, so it cannot tell the library check
    // from a missing file. Here the unregistered folder holds a current full install.
    let (cases, _) = load_family("resume_cancel").expect("golden/resume_cancel loads");
    let case = case(&cases, "resume_cancel--queue-head-registered-path");
    let home = FakeHome::for_case(case);
    let seeded = std::fs::read_to_string(
        home.path()
            .join("Library/Application Support/Steam/steamapps/appmanifest_100.acf"),
    )
    .expect("the seeded manifest");
    let elsewhere = home.path().join("Elsewhere/steamapps");
    std::fs::create_dir_all(&elsewhere).expect("create the folder");
    std::fs::write(elsewhere.join("appmanifest_100.acf"), seeded).expect("write the manifest");
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(case, &scripted, &home);
    let settings = settings_for(case, &home);
    let args = QueueHeadArgs::decode(&json!({
        "appId": "100",
        "params": { "path": format!("{}/Elsewhere", home.text()) },
    }))
    .expect("decodes");
    assert_eq!(
        queue_head_already_installed(&ctx, &settings, &args),
        json!(false)
    );
    // No breadcrumb clear was asked for: nothing is loaded, so any port call is a problem.
    assert!(scripted.problems().is_empty(), "{:?}", scripted.problems());
}
