//! Replays `golden/install_flow` (90.1-05, recorded from the TypeScript native install terminal on a
//! real `SteamGame`) against `install.rs`.
//!
//! Op `install` runs `install::install_with` over `Scripted` and compares every port call and the
//! `{ result, handoff? }` answer. Two recorded facts are not compared byte for byte:
//!
//! - The run token of a `steamlib_session_native` push. The TS token is a per-boot counter and every
//!   recorded case ran in a fresh process, so it starts at 1; the Rust counter is process-wide and this
//!   binary runs many cases. The replay's owner port spells each token the Rust sends as its ordinal in
//!   the case (the first run's token is 1, the second's 2), which is what the recording pins: one token
//!   per run, the same on a run's begin, aborted and end.
//! - An error copy recorded with no i18n catalog: the recording's `error` is the lookup key (plus any
//!   suffix the TS appended); the Rust run renders the inline default through an empty `Catalog`. The
//!   replay compares the key and suffix (90.1-11's rule).
#![cfg(unix)]

mod common;

use common::*;
use std::sync::{Arc, Mutex};

use gamelib_steaminstall::errors::COPIES;
use gamelib_steaminstall::install::{install_with, InstallOpArgs};
use gamelib_steaminstall::ports::{InstallCtx, LibOwner};
use gamelib_steaminstall::update::UpdateSettings;
use serde_json::{json, Value};

/// The process-wide install registry is keyed by app id and every case installs app 100, so two
/// replays must never overlap.
static SERIAL: Mutex<()> = Mutex::new(());

/// The oracle's `createUuidNamer`, shared by every run of one case: the n-th job is `<UUID-n>`.
fn uuid_namer() -> Arc<dyn Fn() -> String + Send + Sync> {
    let next = Mutex::new(0u32);
    Arc::new(move || {
        let mut n = next.lock().unwrap_or_else(|e| e.into_inner());
        *n += 1;
        format!("<UUID-{n}>")
    })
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
                    let mut seen = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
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

/// The copy `recorded` names when it was recorded with no catalog: its key, and the suffix after it.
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

fn op_args(input: &Value) -> Result<InstallOpArgs, String> {
    serde_json::from_value(input.clone()).map_err(|e| format!("input does not decode: {e}"))
}

/// The ctx a case runs against: `Scripted` everywhere, the owner spelling tokens by ordinal.
fn flow_ctx(case: &Case, scripted: &Arc<Scripted>, home: &FakeHome) -> InstallCtx {
    let mut ctx = build_ctx(case, scripted, home);
    ctx.owner = Arc::new(FlowOwner {
        inner: scripted.clone(),
        tokens: Mutex::new(Vec::new()),
    });
    ctx
}

fn run_install(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    home: &FakeHome,
    input: &Value,
    recorded: &Value,
) -> Result<Value, String> {
    let args = op_args(&home.expand(input))?;
    let namer = uuid_namer();
    let mut got = home.normalise(&install_with(ctx, settings, &args, &*namer));
    rekey(&recorded["result"], &mut got["result"])?;
    Ok(got)
}

fn replay(case: &Case) -> Vec<String> {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let settings = settings_for(case, &home);
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let ctx = flow_ctx(case, &scripted, &home);
        scripted.begin(step);
        let got = match step.op() {
            "install" => run_install(&ctx, &settings, &home, step.input(), step.result()),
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
