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
//! - `probe-log-path` (T-28-04): the TypeScript's `probe=on` line carried the probe log's path; the Rust's does not.
//!
//! No line the Rust logs carries a path, the home or a thrown error's text ([`no_line_carries_a_path`]).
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
use gamelib_steambridge::overlay::prepare::{
    prepare_tcp, OverlayContext, OverlayEnv, OverlayPrepareCtx, RegisteredSelection,
    TcpPrepareInput,
};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Value};

const FAMILY: &str = "overlay_prepare";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_PREPARE_FLOOR: usize = 38;

/// The reason word of the delta that replaces a thrown error's text with fixed words.
const THROWN_TEXT: &str = "thrown-text";

/// The reason word of the delta that drops the probe log's path from the `probe=on` line.
const PROBE_LOG_PATH: &str = "probe-log-path";

/// The cases the Rust differs from on purpose, with the kinds of difference (see `deltas.json`).
const DELTAS: [(&str, &[&str]); 1] = [(
    "overlay_prepare--notice-push-is-refused-and-the-toast-still-goes-out",
    &[THROWN_TEXT],
)];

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
    answer: TcpOverlay,
    calls: Vec<Value>,
    logs: Vec<Value>,
    registry: Value,
    problems: Vec<String>,
    home_text: String,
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

/// Rebuilds the case's world, runs `prepare_tcp` over it and collects what the Rust did.
fn run_case(case: &Case) -> Result<Replayed, String> {
    let home = FakeHome::for_case(case);
    seed_clone_tree(case, &home);
    let steps = case.steps();
    let [step] = steps.as_slice() else {
        return Err("an overlay_prepare case holds exactly one step".to_string());
    };
    if step.op() != "prepare_tcp" {
        return Err(format!("an unknown op `{}`", step.op()));
    }
    let input = home.expand(step.input());
    let result = step.result();
    let recorded_calls: Vec<Value> = result["calls"].as_array().cloned().unwrap_or_default();
    let app_id = text(&input, "appId")?.to_string();
    let recorder = Recorder::new();
    let notices = RecordingNotices::new(recorder.clone(), catalog());
    let state = RecordingOverlayState::new(recorder.clone(), &recorded_calls);
    let tools = ScriptedTools::new(recorder.clone(), &recorded_calls, &home);
    let script = StepScript::of(&input, &recorded_calls, &home);
    let steps_port = ScriptedOverlaySteps::new(recorder.clone(), script);

    let env = &input["env"];
    let context = OverlayContext {
        platform: match text(&input, "platform")? {
            "darwin" => "darwin".to_string(),
            other => other.to_string(),
        },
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
    };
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
        shutdown: Shutdown::new(),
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
        answer,
        calls: recorder
            .calls()
            .iter()
            .map(|call| home.normalise(call))
            .collect(),
        logs: recorder.logs(),
        registry: home.normalise(&registry_json(&runners, &app_id)),
        problems,
        home_text: home.text(),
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

    // The answer: the settings and the overlay launch, with this run's home spelled `<HOME>`.
    let normalise = |value: Value| -> Value {
        let text = replayed.home_text.clone();
        serde_json::from_str(&value.to_string().replace(&text, common::HOME_TOKEN))
            .expect("a normalised answer")
    };
    let settings = normalise(reduce_settings(&replayed.answer.settings));
    if settings != result["settings"] {
        problems.push(format!(
            "the answered settings differ:\n  rust:      {settings}\n  recording: {}",
            result["settings"]
        ));
    }
    let launch = normalise(launch_json(&replayed.answer.overlay));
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
