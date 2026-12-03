//! Replays `golden/resume_cancel` (90.1-05, recorded from the TypeScript startup resume, cancel-delete
//! and queue-head revalidation on a real `SteamGame`) against `resume.rs`, `cancel_delete.rs` and
//! `queue_head.rs`.
//!
//! The replay dispatches on each step's `op`:
//! - `resumeInterruptedSteamInstall`: `resume::resume_interrupted_install_with`, answering `null`.
//! - `getSteamResumeBreadcrumbAppIds`: `resume::resume_breadcrumb_app_ids`.
//!
//! Every port call is compared through `Scripted`; the files the step removed and created are read
//! from the fake HOME before and after it and compared with the recording's `files`.
//!
//! Unix only, like golden_install_flow: every case is darwin-recorded with `/` paths.
#![cfg(unix)]

mod common;

use common::*;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_steaminstall::ports::LibOwner;
use gamelib_steaminstall::resume::{
    resume_breadcrumb_app_ids, resume_interrupted_install_with, ResumeArgs,
};
use gamelib_steaminstall::update::UpdateSettings;
use serde_json::{json, Value};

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
        self.inner.op(op, args)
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

/// The recorded `files.created` / `files.removed` as a set.
fn recorded_set(list: Vec<Value>) -> BTreeSet<String> {
    list.iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn run_step(
    case: &Case,
    step: &Step,
    scripted: &Arc<Scripted>,
    home: &FakeHome,
) -> Result<Value, String> {
    let mut ctx = build_ctx(case, scripted, home);
    ctx.owner = Arc::new(SeedOwner {
        inner: scripted.clone(),
        ids: seed_ids(case),
    });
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
        other => Err(format!("unknown op {other}")),
    }
}

fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        scripted.begin(step);
        let before = files_under(home.path());
        match run_step(case, step, &scripted, &home) {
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
