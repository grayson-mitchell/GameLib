//! The `overlay_prepare` family (97.2-04) replayed through `gamelib_steambridge::overlay::prepare::prepare_tcp`: the overlay's
//! TCP preparation, held to the goldens `steamBridgeOverlayPrepare.oracle.test.ts` recorded from the real `prepareTcpOverlay`
//! (`launchOverlay.ts`) and everything it calls.
//!
//! **What a recorded case is.** One `prepare_tcp` step over a fake HOME the golden's seed rebuilds (the installed CrossOver,
//! the overlay clone, Mac Steam's dylibs, the built dylibs, the title's config). `input` is what the head hands the
//! preparation plus what the case scripted (the policy's reads, the three overlay variables, the platform); `result` is
//! `{ settings, overlayLaunch, calls, logs, registry }`:
//! - `calls`: every effect, in the order it was made, each with `logsBefore` (the count of lines logged before it): a `tool`
//!   run of the clone core, the `cx-bin-dir` lookup, a wineserver `stop`, a `publish-notice` push, an OS `notify` and a
//!   `bridge-settings` read;
//! - `logs`: every line logged, `{ level, line }`;
//! - `registry`: the runner the registry holds afterwards.
//!
//! The Rust runs the real clone core over [`ScriptedTools`] (answered from the recorded tool runs, a `cp` doing what its reply's
//! `effect` names to the disk), the real file checks over the rebuilt tree, and [`ScriptedOverlaySteps`] and
//! [`RecordingOverlayState`] for the rest. Its calls and lines land in one [`Recorder`], and the whole of it is held to the
//! recording: a call the TypeScript did not make, one that differs, one made in another order, and one the Rust did not make
//! each fail the case. The answer and the registry are held too.
//!
//! **Deltas** (`overlay_prepare/deltas.json`, [`DELTAS`]): where the Rust differs on purpose, the case is named here and in
//! the file with the reason. A delta is never a re-record.
//! - `thrown-text` (RESEARCH delta 3, T-28-04): the TypeScript's line carried a thrown error's text after fixed words; the
//!   Rust's line is the fixed words (the recorded line is cut at them);
//! - `probe-log-path` (T-28-04): the TypeScript's `probe=on` line carried the probe log's path; the Rust's does not;
//! - `cp-stderr` (97.2-09, T-97.2-31): the clone's cause ended in `cp`'s own stderr, which names the source and the partial
//!   directory under the home; the Rust's cause is the two exit codes (`clone failed (cp -c 1, cp -R 1)`).
//!
//! No line the Rust logs carries a path, the home or a thrown error's text ([`no_line_carries_a_path`]).
//!
//! **A quit mid-clone** has no TypeScript twin (the TypeScript never cancelled a clone), so it is a test of its own, not a
//! recording: [`a_quit_during_the_clone_answers_no_overlay_and_says_nothing`] cancels the quit token when the clone's `cp`
//! starts and holds the answer to no overlay, no notice and no registrant left held (T-97.2-16).
//!
//! **The `overlay_input_arg` op** records the input dylib's route asked directly, which is the only way to reach the DRM
//! route (the preparation never asks for it); its answer is the dylib's path or `null`, and the lines it logged.
//!
//! **The `overlay_tokens` op** (97.2-06) records the DRM route's token function (`prepareOverlayTokens`) asked directly: the
//! inputs, then the `CX_ENV` tokens, answered as `{status: 'ok', tokens}` or `{status: 'error', step, cause}`. The Rust is
//! `overlay::prepare::prepare_overlay_tokens`, the same function `prepare_drm_tokens` calls.
//!
//! **The two-profile rule.** This is the isolated half: every tree is seeded in a fresh temp directory, nothing reads the
//! operator's profile.

#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::overlay_steps::{
    seed_clone_tree, FixedSource, Recorder, RecordingNotices, RecordingOverlayState,
    ScriptedOverlaySteps, ScriptedTools, StepScript,
};
use common::{load_family_in, report, Case, FakeHome, BASE_MS};
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::runner_settings::{drm_runner_entry, DrmBridgeRunner};
use gamelib_steambridge::head::ports::{OverlayLaunch, SettingsSource, TcpOverlay};
use gamelib_steambridge::head::settings::{RunnerKind, RunnerRegistry};
use gamelib_steambridge::overlay::input_fix::OverlayProbe;
use gamelib_steambridge::overlay::input_fix::{overlay_input_arg, OverlayRoute};
use gamelib_steambridge::overlay::prepare::{
    prepare_overlay_tokens, prepare_tcp, OverlayContext, OverlayEnv, OverlayPrepareCtx,
    RegisteredSelection, TcpPrepareInput,
};
use gamelib_steambridge::overlay::tokens::OverlayEnvArgs;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Value};

const FAMILY: &str = "overlay_prepare";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_PREPARE_FLOOR: usize = 67;

/// The reason word of the delta that replaces a thrown error's text with fixed words.
const THROWN_TEXT: &str = "thrown-text";

/// The reason word of the delta that drops the probe log's path from the `probe=on` line.
const PROBE_LOG_PATH: &str = "probe-log-path";

/// The reason word of the delta that drops `cp`'s stderr from the clone's cause.
const CP_STDERR: &str = "cp-stderr";

/// The cases the Rust differs from on purpose, with the kinds of difference (see `deltas.json`).
const DELTAS: [(&str, &[&str]); 13] = [
    (
        "overlay_prepare--a-second-read-throws-and-the-handed-settings-are-kept",
        &[THROWN_TEXT],
    ),
    (
        "overlay_prepare--a-step-throws-after-the-registration",
        &[THROWN_TEXT],
    ),
    (
        "overlay_prepare--a-step-throws-after-the-registration-with-a-previous-overlay-runner",
        &[THROWN_TEXT],
    ),
    (
        "overlay_prepare--input-fix-dylib-that-cannot-be-read-is-missing",
        &[THROWN_TEXT],
    ),
    (
        "overlay_prepare--notice-push-is-refused-and-the-toast-still-goes-out",
        &[THROWN_TEXT],
    ),
    ("overlay_prepare--probe-armed", &[PROBE_LOG_PATH]),
    (
        "overlay_prepare--probe-armed-but-the-trace-root-cannot-be-made",
        &[THROWN_TEXT],
    ),
    (
        "overlay_prepare--probe-armed-with-a-valid-experiment",
        &[PROBE_LOG_PATH],
    ),
    (
        "overlay_prepare--probe-armed-with-an-invalid-experiment",
        &[PROBE_LOG_PATH],
    ),
    (
        "overlay_prepare--probe-armed-with-the-block-experiment",
        &[PROBE_LOG_PATH],
    ),
    ("overlay_prepare--the-policy-read-fails", &[THROWN_TEXT]),
    ("overlay_prepare--step-clone-both-copies-fail", &[CP_STDERR]),
    (
        "overlay_prepare--the-settings-read-throws-on-the-fallback-engine",
        &[THROWN_TEXT],
    ),
];

fn deltas_of(case: &str) -> &'static [&'static str] {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, kinds)| *kinds)
        .unwrap_or(&[])
}

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

/// The fixed words a delta cuts the recorded line down to: the Rust never logs what follows them.
const THROWN_TEXT_MARKERS: [&str; 4] = [
    ", launching without the overlay",
    "overlay notice could not be pushed",
    "reason=missing",
    "probe=unavailable",
];

/// The recorded line as the Rust is held to it, under the case's deltas.
fn delta_line(line: &str, kinds: &[&str]) -> String {
    let mut line = line.to_string();
    if kinds.contains(&THROWN_TEXT) {
        for marker in THROWN_TEXT_MARKERS {
            if let Some(at) = line.find(marker) {
                line.truncate(at + marker.len());
                break;
            }
        }
    }
    if kinds.contains(&CP_STDERR) {
        // `cause=clone-failed-_cp--c-1,-cp--R-1_:-<stderr>`: the Rust's cause stops at the closing parenthesis (`_`).
        if let Some(at) = line.find("_:-") {
            line.truncate(at + 1);
        }
    }
    if kinds.contains(&PROBE_LOG_PATH) {
        if let (Some(log), Some(experiment)) = (line.find(" log="), line.find(" experiment=")) {
            if log < experiment {
                line = format!("{}{}", &line[..log], &line[experiment..]);
            }
        }
    }
    line
}

/// The settings members a recording holds: the wine installation, the bottle and the prefix.
fn reduce_settings(settings: &GameSettingsView) -> Value {
    let wine = &settings.wine_version;
    let mut installation = json!({
        "bin": wine.bin,
        "name": wine.name,
        "type": serde_json::to_value(wine.kind).expect("a wine kind"),
    });
    if let Some(server) = &wine.wineserver {
        installation["wineserver"] = json!(server);
    }
    json!({
        "wineVersion": installation,
        "wineCrossoverBottle": settings.wine_crossover_bottle,
        "winePrefix": settings.wine_prefix,
    })
}

fn launch_json(overlay: &Option<OverlayLaunch>) -> Value {
    match overlay {
        None => Value::Null,
        Some(OverlayLaunch::CxEnv { tokens, runner_bin }) => {
            json!({ "kind": "cx-env", "tokens": tokens, "runnerBin": runner_bin })
        }
        Some(OverlayLaunch::Env { vars }) => json!({
            "kind": "env",
            "vars": vars.iter().map(|v| json!({ "key": v.key, "value": v.value })).collect::<Vec<_>>(),
        }),
    }
}

fn registry_json(runners: &RunnerRegistry, app_id: &str) -> Value {
    match runners.get(app_id) {
        None => Value::Null,
        Some(entry) => json!({
            "kind": match entry.kind {
                RunnerKind::Overlay => "overlay",
                RunnerKind::Drm => "drm",
            },
            "wineVersion": reduce_settings(&entry.settings)["wineVersion"],
        }),
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
}

fn settings_of(value: &Value) -> Result<GameSettingsView, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("settings do not read: {e}"))
}

fn kind_of(word: &str) -> Result<RunnerKind, String> {
    match word {
        "overlay" => Ok(RunnerKind::Overlay),
        "drm" => Ok(RunnerKind::Drm),
        other => Err(format!("an unknown runner kind `{other}`")),
    }
}

fn runner_of(v: &Value) -> Result<DrmBridgeRunner, String> {
    Ok(DrmBridgeRunner {
        crossover_build: text(v, "crossoverBuild")?.to_string(),
        runner_dir: text(v, "runnerDir")?.to_string(),
        cx_root: text(v, "cxRoot")?.to_string(),
        wrapper_bin: text(v, "wrapperBin")?.to_string(),
        wineloader_bin: text(v, "wineloaderBin")?.to_string(),
        wineserver_bin: text(v, "wineserverBin")?.to_string(),
        windows_dll_dir: text(v, "windowsDllDir")?.to_string(),
        unix_dll_dir: text(v, "unixDllDir")?.to_string(),
    })
}

fn opt_text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// Compares the Rust's observed list to the recorded one, naming the first difference.
fn differs(what: &str, found: &[Value], recorded: &[Value]) -> Vec<String> {
    let mut problems = Vec::new();
    for (at, (rust, ts)) in found.iter().zip(recorded).enumerate() {
        if rust != ts {
            problems.push(format!(
                "{what} #{at} differs:\n  rust:      {rust}\n  recording: {ts}"
            ));
        }
    }
    if found.len() != recorded.len() {
        problems.push(format!(
            "{what}: the Rust made {}, the recording holds {}",
            found.len(),
            recorded.len()
        ));
    }
    problems
}

/// What a replay of one case came to.
struct Replayed {
    /// The preparation's answer; `None` for the `overlay_input_arg` op.
    answer: Option<TcpOverlay>,
    /// The `overlay_input_arg` op's answer: the dylib's path or `null`.
    candidate: Value,
    calls: Vec<Value>,
    logs: Vec<Value>,
    registry: Value,
    problems: Vec<String>,
    home_text: String,
    /// The shutdown the preparation ran over (`None` for the `overlay_input_arg` op).
    shutdown: Option<Shutdown>,
    /// The `overlay_tokens` op's answer (`{status, tokens}` or `{status, step, cause}`); `Null` for the other ops.
    tokens: Value,
}

fn catalog() -> Catalog {
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    Catalog::load(&locales, "en")
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

/// The machine and the install a case ran as, from its input.
fn context_of(home: &FakeHome, input: &Value) -> Result<OverlayContext, String> {
    let env = &input["env"];
    Ok(OverlayContext {
        platform: input["platform"].as_str().unwrap_or("darwin").to_string(),
        app_folder: home.path().join("Library/Application Support/GameLib"),
        user_home: home.path().to_path_buf(),
        shim: home.path().join(text(&input["paths"], "shim")?),
        input_dylib: home.path().join(text(&input["paths"], "input")?),
        probe_dylib: home.path().join(text(&input["paths"], "probe")?),
        env: OverlayEnv {
            input_fix: opt_text(&env["inputFix"]),
            input_probe: opt_text(&env["probe"]),
            release_experiment: opt_text(&env["experiment"]),
        },
    })
}

/// The `overlay_input_arg` op: the route-scoped input dylib, asked directly. The answer is the dylib's path (or `null`) and
/// the lines logged; no effect is made.
fn run_input_arg(home: &FakeHome, step: &common::Step) -> Result<Replayed, String> {
    let input = home.expand(step.input());
    let app_id = text(&input, "appId")?.to_string();
    let route = match text(&input, "route")? {
        "tcp-clone" => OverlayRoute::TcpClone,
        "env" => OverlayRoute::Env,
        "drm" => OverlayRoute::Drm,
        other => return Err(format!("an unknown route `{other}`")),
    };
    let recorder = Recorder::new();
    let notices = RecordingNotices::new(recorder.clone(), catalog());
    let context = context_of(home, &input)?;
    let candidate = overlay_input_arg(&context, &*notices, &app_id, route);
    Ok(Replayed {
        answer: None,
        candidate: home.normalise(&json!(candidate.map(|p| p.to_string_lossy().into_owned()))),
        calls: Vec::new(),
        logs: recorder.logs(),
        registry: Value::Null,
        problems: Vec::new(),
        home_text: home.text(),
        shutdown: None,
        tokens: Value::Null,
    })
}

/// The `overlay_tokens` op: the DRM route's token function over the case's tree, asked directly. The answer is the tokens or
/// the step and cause of the refusal; nothing is logged and no effect is made.
fn run_tokens(home: &FakeHome, step: &common::Step) -> Result<Replayed, String> {
    let input = home.expand(step.input());
    let paths = &input["paths"];
    let at = |key: &str| -> Result<String, String> {
        Ok(home
            .path()
            .join(text(paths, key)?)
            .to_string_lossy()
            .into_owned())
    };
    let probe = match input["probe"].as_object() {
        Some(_) => Some(OverlayProbe {
            dylib_path: at("probe")?,
            log_path: at("probeLog")?,
            experiment: opt_text(&input["probe"]["experiment"]),
        }),
        None => None,
    };
    let args = OverlayEnvArgs {
        app_id: text(&input, "appId")?.to_string(),
        shim_path: at("shim")?,
        steam_bin_dir: at("steamDir")?,
        cmdtab_path: None,
        input_module_path: if input["inputModule"].as_bool() == Some(true) {
            Some(at("input")?)
        } else {
            None
        },
        probe,
    };
    let tokens = match prepare_overlay_tokens(&args) {
        Ok(tokens) => json!({ "status": "ok", "tokens": tokens }),
        Err(error) => {
            json!({ "status": "error", "step": error.step.as_str(), "cause": error.cause })
        }
    };
    Ok(Replayed {
        answer: None,
        candidate: Value::Null,
        calls: Vec::new(),
        logs: Vec::new(),
        registry: Value::Null,
        problems: Vec::new(),
        home_text: home.text(),
        shutdown: None,
        tokens: home.normalise(&tokens),
    })
}

/// Rebuilds the case's world, runs `prepare_tcp` over it and collects what the Rust did.
fn run_case(case: &Case) -> Result<Replayed, String> {
    run_case_with(case, false)
}

/// [`run_case`], optionally with GameLib quitting when the clone's `cp` starts.
fn run_case_with(case: &Case, quit_on_cp: bool) -> Result<Replayed, String> {
    let home = FakeHome::for_case(case);
    seed_clone_tree(case, &home);
    let steps = case.steps();
    let [step] = steps.as_slice() else {
        return Err("an overlay_prepare case holds exactly one step".to_string());
    };
    match step.op() {
        "prepare_tcp" => {}
        "overlay_input_arg" => return run_input_arg(&home, step),
        "overlay_tokens" => return run_tokens(&home, step),
        other => return Err(format!("an unknown op `{other}`")),
    }
    let input = home.expand(step.input());
    let result = step.result();
    let recorded_calls: Vec<Value> = result["calls"].as_array().cloned().unwrap_or_default();
    let app_id = text(&input, "appId")?.to_string();
    let recorder = Recorder::new();
    let notices = RecordingNotices::new(recorder.clone(), catalog());
    let state = RecordingOverlayState::new(recorder.clone(), &recorded_calls);
    let tools = ScriptedTools::new(recorder.clone(), &recorded_calls, &home);
    let shutdown = Shutdown::new();
    if quit_on_cp {
        tools.quit_on_cp(shutdown.token());
    }
    let script = StepScript::of(&input, &recorded_calls, &home);
    let steps_port = ScriptedOverlaySteps::new(recorder.clone(), script);

    let context = context_of(&home, &input)?;
    let settings_value = input["settings"].clone();
    // The registry refusing the overlay runner is the TypeScript's `setOverlayBridgeRunner` answering false; the Rust's
    // refusal is the runner's settings not reading, which a global of the wrong type makes happen.
    let mut global = settings_value.clone();
    if input["refuseRegistration"].as_bool() == Some(true) {
        global["enviromentOptions"] = json!("refused");
    }
    let crossover = json!({
        "bin": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine").to_string_lossy(),
        "name": "CrossOver",
        "type": "crossover",
        "wineserver": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver").to_string_lossy(),
    });
    let source: Arc<dyn SettingsSource> = Arc::new(FixedSource {
        global,
        crossover: Some(crossover),
    });
    let settings = settings_of(&settings_value)?;
    let previous_runner = match input.get("previousRunner").filter(|v| !v.is_null()) {
        None => None,
        Some(previous) => {
            let runner = runner_of(&previous["runner"])?;
            let kind = kind_of(text(previous, "kind")?)?;
            Some(
                drm_runner_entry(&*source, &app_id, &runner, kind)
                    .map_err(|word| format!("the previous runner does not register: {word}"))?,
            )
        }
    };
    let facts: Option<BottleFacts> = match input.get("facts").filter(|v| !v.is_null()) {
        None => None,
        Some(facts) => Some(
            serde_json::from_value(facts.clone()).map_err(|e| format!("facts do not read: {e}"))?,
        ),
    };
    let selection = input
        .get("selection")
        .filter(|v| !v.is_null())
        .map(|s| RegisteredSelection {
            non_crossover: s["nonCrossover"].as_bool() == Some(true),
            reason: s["reason"].as_str().unwrap_or_default().to_string(),
        });
    let suffixes: std::sync::Mutex<std::collections::VecDeque<String>> = std::sync::Mutex::new(
        input["suffixes"]
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    );
    let runners = Arc::new(RunnerRegistry::new());
    let ctx = OverlayPrepareCtx {
        context,
        steps: steps_port.clone(),
        notices: notices.clone(),
        state: state.clone(),
        runners: runners.clone(),
        settings: source,
        tools: tools.clone(),
        flights: Arc::new(RunnerFlights::new()),
        shutdown: shutdown.clone(),
        clock: Arc::new(|| BASE_MS),
        partial_suffix: Some(Arc::new(move || {
            suffixes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
                .unwrap_or_else(|| "ZzZzZz".to_string())
        })),
    };
    let request = TcpPrepareInput {
        app_id: app_id.clone(),
        settings,
        previous_runner,
        selection,
        overlay_off: input["overlayOff"].as_bool() == Some(true),
        facts,
    };
    let answer = runtime().block_on(prepare_tcp(&ctx, request));
    let mut problems = tools.problems();
    problems.extend(steps_port.problems());
    Ok(Replayed {
        answer: Some(answer),
        candidate: Value::Null,
        calls: recorder
            .calls()
            .iter()
            .map(|call| home.normalise(call))
            .collect(),
        logs: recorder.logs(),
        registry: home.normalise(&registry_json(&runners, &app_id)),
        problems,
        home_text: home.text(),
        shutdown: Some(shutdown),
        tokens: Value::Null,
    })
}

/// Holds one replayed case to its recording.
fn compare(case: &Case, replayed: &Replayed) -> Vec<String> {
    let steps = case.steps();
    let result = steps[0].result();
    let kinds = deltas_of(&case.id);
    let mut problems = replayed.problems.clone();

    let recorded_calls: Vec<Value> = result["calls"].as_array().cloned().unwrap_or_default();
    problems.extend(differs("call", &replayed.calls, &recorded_calls));

    let recorded_logs: Vec<Value> = result["logs"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|l| {
                    json!({
                        "level": l["level"],
                        "line": delta_line(l["line"].as_str().unwrap_or_default(), kinds),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    problems.extend(differs("log line", &replayed.logs, &recorded_logs));

    if !replayed.tokens.is_null() {
        // The `overlay_tokens` op: the tokens, or the refusal's step and cause, nothing else.
        if replayed.tokens != result["answer"] {
            problems.push(format!(
                "the token answer differs:\n  rust:      {}\n  recording: {}",
                replayed.tokens, result["answer"]
            ));
        }
        return problems;
    }
    let Some(answer) = &replayed.answer else {
        // The `overlay_input_arg` op: the dylib answered and the lines logged, nothing else.
        if replayed.candidate != result["candidate"] {
            problems.push(format!(
                "the input dylib differs:\n  rust:      {}\n  recording: {}",
                replayed.candidate, result["candidate"]
            ));
        }
        return problems;
    };
    // The answer: the settings and the overlay launch, with this run's home spelled `<HOME>`.
    let normalise = |value: Value| -> Value {
        let text = replayed.home_text.clone();
        serde_json::from_str(&value.to_string().replace(&text, common::HOME_TOKEN))
            .expect("a normalised answer")
    };
    let settings = normalise(reduce_settings(&answer.settings));
    if settings != result["settings"] {
        problems.push(format!(
            "the answered settings differ:\n  rust:      {settings}\n  recording: {}",
            result["settings"]
        ));
    }
    let launch = normalise(launch_json(&answer.overlay));
    if launch != result["overlayLaunch"] {
        problems.push(format!(
            "the overlay launch differs:\n  rust:      {launch}\n  recording: {}",
            result["overlayLaunch"]
        ));
    }
    if replayed.registry != result["registry"] {
        problems.push(format!(
            "the registry differs:\n  rust:      {}\n  recording: {}",
            replayed.registry, result["registry"]
        ));
    }
    problems
}

fn replay_case(case: &Case) -> Result<(), Vec<String>> {
    let replayed = run_case(case).map_err(|e| vec![e])?;
    let problems = compare(case, &replayed);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

#[test]
fn the_overlay_prepare_goldens_replay_through_the_rust_preparation() {
    let (cases, manifest) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    assert!(
        cases.len() >= OVERLAY_PREPARE_FLOOR,
        "the family holds {} cases, the floor is {OVERLAY_PREPARE_FLOOR}",
        cases.len()
    );
    assert!(
        manifest.floor >= OVERLAY_PREPARE_FLOOR,
        "MANIFEST.json's floor {} is below the test's own {OVERLAY_PREPARE_FLOOR}",
        manifest.floor
    );
    let mut failures = Vec::new();
    for case in &cases {
        if let Err(problems) = replay_case(case) {
            failures.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ from the recording:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
    report(FAMILY, cases.len(), manifest.floor);
}

/// No line the Rust logs carries a path, the home or a thrown error's text (T-28-04).
#[test]
fn no_line_carries_a_path() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    for case in &cases {
        let replayed = run_case(case).expect("replay");
        for line in &replayed.logs {
            let line = line["line"].as_str().unwrap_or_default();
            assert!(
                !line.contains(&replayed.home_text)
                    && !line.contains("/Users/")
                    && !line.contains('~'),
                "{}: a line carries a path: {line}",
                case.id
            );
        }
    }
}

#[test]
fn deltas_json_names_exactly_the_documented_deltas() {
    let path = golden_root().join(FAMILY).join("deltas.json");
    if DELTAS.is_empty() {
        assert!(
            !path.exists(),
            "deltas.json exists but the replay names no delta"
        );
        return;
    }
    let text = std::fs::read_to_string(&path).expect("deltas.json");
    let recorded: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let named: BTreeSet<&str> = DELTAS.iter().map(|(id, _)| *id).collect();
    let found: BTreeSet<&str> = recorded
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(named, found, "deltas.json and DELTAS name different cases");
}

#[test]
fn a_tampered_recording_fails_the_replay() {
    let (mut cases, _) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    let case = cases.first_mut().expect("a case");
    case.value["steps"][0]["result"]["calls"][0]["logsBefore"] = json!(99);
    assert!(
        replay_case(case).is_err(),
        "a recording that differs must fail the replay"
    );
}

/// A recorded line, answer or registry that the Rust does not make is a failure, not a pass.
#[test]
fn a_tampered_line_answer_or_registry_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    let built = cases
        .iter()
        .find(|c| c.id == "overlay_prepare--tcp-clone-cached")
        .expect("the tracer case");
    for (member, value) in [
        ("logs", json!([])),
        ("overlayLaunch", json!(null)),
        ("registry", json!(null)),
        ("settings", json!({})),
    ] {
        let mut case = built.clone();
        case.value["steps"][0]["result"][member] = value;
        assert!(
            replay_case(&case).is_err(),
            "a tampered `{member}` must fail the replay"
        );
    }
    // The input dylib's op is held to its answer too.
    let direct = cases
        .iter()
        .find(|c| {
            c.id == "overlay_prepare--input-arg-tcp-clone-route-answers-the-dylib-and-logs-nothing"
        })
        .expect("the direct case");
    let mut tampered = direct.clone();
    tampered.value["steps"][0]["result"]["candidate"] = json!(null);
    assert!(replay_case(&tampered).is_err());
}

/// T-97.2-16: GameLib quits while the overlay clone is being built. The preparation holds its registrant for the clone, the
/// clone answers `Cancelled`, and the answer is no overlay with nothing said: no notice, no push, no wineserver end, no
/// registration. The registrant is released, so the exit waits for nothing.
#[test]
fn a_quit_during_the_clone_answers_no_overlay_and_says_nothing() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    let built = cases
        .iter()
        .find(|c| c.id == "overlay_prepare--tcp-clone-built")
        .expect("the fresh-build case");
    let replayed = run_case_with(built, true).expect("replay");
    let answer = replayed.answer.as_ref().expect("an answer");
    assert!(answer.overlay.is_none(), "a quit leaves no overlay");
    for call in &replayed.calls {
        let kind = call["kind"].as_str().unwrap_or_default();
        assert!(
            !["notify", "publish-notice", "stop", "bridge-settings"].contains(&kind),
            "a quit made a `{kind}` call: {call}"
        );
    }
    assert_eq!(replayed.registry, Value::Null, "nothing was registered");
    assert!(
        replayed.logs.iter().all(|l| !l["line"]
            .as_str()
            .unwrap_or_default()
            .starts_with("[bridge-notice]")),
        "a quit raised a notice: {:?}",
        replayed.logs
    );
    let shutdown = replayed.shutdown.as_ref().expect("the shutdown");
    assert!(
        shutdown.drain(std::time::Duration::ZERO).is_empty(),
        "the preparation left a registrant held"
    );
}

/// A recorded step of an op this replay does not know fails it, so a step can never be skipped.
#[test]
fn an_unknown_op_fails_the_replay() {
    let (mut cases, _) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    let case = cases.first_mut().expect("a case");
    case.value["steps"][0]["op"] = json!("somewhere_else");
    assert!(replay_case(case).is_err());
}

/// The family records all three ops, and every case's tag is the one the plan names for it.
#[test]
fn the_family_holds_every_op_and_the_overlay_launch_floor() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("load the family");
    let ops: BTreeSet<String> = cases
        .iter()
        .flat_map(|c| c.steps())
        .map(|s| s.op().to_string())
        .collect();
    assert_eq!(
        ops,
        BTreeSet::from([
            "overlay_input_arg".to_string(),
            "overlay_tokens".to_string(),
            "prepare_tcp".to_string()
        ])
    );
    let launches = cases.iter().filter(|c| c.tag() == "overlay-launch").count();
    assert!(launches >= 50, "{launches} overlay-launch cases");
}
