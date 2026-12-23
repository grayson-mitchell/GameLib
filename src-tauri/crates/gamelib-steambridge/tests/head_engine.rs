//! TCP engine selection (97-09, `head::engine`) replayed over the `launch_head` goldens (97-01) the TypeScript recorded
//! from `selectLaunchEngine` (`bridgeLaunchNotices.ts`).
//!
//! **What a recorded step is.** One `play` over the head rig: every `rust` entry is a `rustInvoke` the TypeScript made,
//! in order. The engine segment is the contiguous run of `engine_*` ops (and the `steambridge_session_phase` read
//! just before the decision and the prepare): the head's own earlier steps (the bottle settle, the exe resolve, the PE
//! scans) and later ones (the shim placement, the launch op) are other plans', so they are trimmed off the recording.
//!
//! **How a segment is held.** [`select_launch_engine`] runs over [`ReplayEngine`] (every recorded engine call asserted
//! against the next recorded entry, channel and arguments, in order), [`ReplaySettings`] and [`ReplayNoticePorts`]
//! (`tests/head_ports`), on a fake HOME seeded from the case. [`Scripted::finish`] holds the frames, the toasts and the
//! calls to the recording; this file holds the answer, the log lines and the settings.
//!
//! **The caller's half.** A refused launch is followed, in the TypeScript, by the head's own `dropEngineSelection` and
//! `done` status (`gameBridgeLaunch.ts`); those belong to `head::run` (97-10). The replay plays that half itself, through
//! the same port, so the recording is consumed whole: a refusal that left the caller's clear or status unexplained would
//! fail here.
//!
//! **Named deltas** (only the first changes a word a player reads):
//! - *A busy bottle is not a shared bottle* (95 IN-05, quick 261223-ib9): [`common::BOTTLE_BUSY_CASE`] recorded the
//!   shared-bottle key and tag, which told the player to reinstall. [`common::with_bottle_busy_delta`] puts the
//!   bottle-busy ones in a clone of the recorded step before the replay.
//! - *The rig had no catalogue loaded*, so its recorded dialogs and toasts carry the catalogue key
//!   (`gamelib:steam.engine.sharedBottle`) where a player reads English. The replay answers every copy as its key; the
//!   copy itself (default text and parameters) is held by the scenario tests below, over the shipped English catalogue.
//! - *A rejected engine call* printed `Error: <word>` in the TypeScript (a JavaScript `Error`) and prints `<word>`
//!   here, as `head::notices` does for the notice counter's refusal ([`rust_line_of`]).
//! - *The recorder's own lines* (`bridgeVerdict:`, `overlay=`, `launching appId`) belong to the head's other steps and
//!   are not part of the engine segment's log.

mod common;
mod head_ports;
#[path = "head_engine/scenarios.rs"]
mod scenarios;

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::engine::{select_launch_engine, EngineChoice, EngineRequest};
use gamelib_steambridge::head::known_fixes::{settings_value, with_user_game_env};
use gamelib_steambridge::head::ports::EnginePorts;
use gamelib_steambridge::head::settings::{
    bridge_bottle_settings, RunnerEntry, RunnerKind, RunnerRegistry,
};
use gamelib_steaminstall::ports::Frontend;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use head_ports::{engine_ctx, ReplayEngine, ReplayNoticePorts, ReplaySettings};
use serde_json::{json, Value};
use std::future::Future;

const FAMILY: &str = "launch_head";

/// The tag the recorder gave the engine cases.
const ENGINE_TAG: &str = "builtin-engine-selection";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of
/// engine cases of the family.
const ENGINE_FLOOR: usize = 11;

/// The floor of the settings replay: the cases of the family that reach the launch op (26 at the 49-case family).
const SETTINGS_FLOOR: usize = 26;

/// The tracer: the first launch of a title whose CrossOver is missing, which falls back to the built-in engine.
const TRACER: &str = "launch_head--engine-builtin-when-crossover-missing";

/// The game's title in the head rig (`FIXTURE_TITLE`).
const TITLE: &str = "Launch Fixture";

/// Runs `future` to its end on a current-thread runtime.
fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime")
        .block_on(future)
}

// ---------------------------------------------------------------------------------------------
// The recording
// ---------------------------------------------------------------------------------------------

/// Whether a recorded channel is part of the engine segment.
fn is_engine_channel(channel: &str) -> bool {
    channel.starts_with("engine_") || channel == "steambridge_session_phase"
}

fn channel_of(entry: &Value) -> &str {
    entry["channel"].as_str().unwrap_or_default()
}

/// The engine segment of a step's `rust` entries as `(entries before it, entries after it)`: the contiguous run that
/// starts at the first `engine_*` entry (or the session-phase read just before it) and runs while every entry is an
/// engine channel. `None` when the step holds no engine call.
fn engine_segment(entries: &[Value]) -> Option<(usize, usize)> {
    let mut first = entries
        .iter()
        .position(|e| channel_of(e).starts_with("engine_"))?;
    if first > 0 && channel_of(&entries[first - 1]) == "steambridge_session_phase" {
        first -= 1;
    }
    let mut end = first;
    while end < entries.len() && is_engine_channel(channel_of(&entries[end])) {
        end += 1;
    }
    Some((first, entries.len() - end))
}

/// The recorded `rust` entries of a step, by channel.
fn recorded<'a>(entries: &'a [Value], channel: &str) -> Vec<&'a Value> {
    entries
        .iter()
        .filter(|e| channel_of(e) == channel)
        .collect()
}

/// What the recording held of the global settings and of CrossOver's wine, which a seed does not carry (the rig held
/// them in memory): the global settings are the `fallbackSettings` of the bottle prepare, and CrossOver's wine is the
/// wine installation the CrossOver `crossoverSettings` or the launch settings were recorded with.
fn recorded_settings_inputs(entries: &[Value]) -> (Value, Option<Value>) {
    let prepares = recorded(entries, "engine_bottle_prepare");
    let global = prepares
        .first()
        .map_or_else(|| json!({}), |p| p["args"][0]["fallbackSettings"].clone());
    let crossover = prepares
        .iter()
        .find_map(|p| p["args"][0].get("crossoverSettings"))
        .map(|s| s["wineVersion"].clone())
        .or_else(|| {
            recorded(entries, "steambridge_launch")
                .first()
                .and_then(|launch| {
                    let wine = &launch["args"][0]["redistSettings"]["wineVersion"];
                    (wine["type"] == json!("crossover")).then(|| wine.clone())
                })
        });
    (global, crossover)
}

/// The recorded log lines the engine segment owns, in order, as the Rust prints them.
fn owned_logs(step: &Step, home: &FakeHome) -> Vec<(String, String)> {
    step.result()["logs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|log| {
            let message = home.expand_text(log["message"].as_str()?);
            let other = message.starts_with("bridgeVerdict:")
                || message.contains("overlay=")
                || message.contains("launching appId");
            (!other).then(|| {
                (
                    log["level"].as_str().unwrap_or("info").to_string(),
                    rust_line_of(&message),
                )
            })
        })
        .collect()
}

/// A recorded line as the Rust prints it: a rejected call's `Error: ` prefix is the JavaScript `Error`'s `toString`, and the
/// free text of a port's error or detail (which may carry a path, T-28-04, 97.3-03) is not formatted into a line: the fixed
/// step word stands where the text was.
fn rust_line_of(line: &str) -> String {
    let line = line.replace(
        "could not record the launch decision: Error: ",
        "could not record the launch decision: ",
    );
    // The text after a marker, up to its terminator (or the end of the line), is replaced.
    let cut = |line: String, marker: &str, end: &str, word: &str| -> String {
        let Some(at) = line.find(marker) else {
            return line;
        };
        let from = at + marker.len();
        let to = line[from..].find(end).map_or(line.len(), |i| from + i);
        format!("{}{}{}", &line[..from], word, &line[to..])
    };
    let line = cut(
        line,
        "could not record the launch decision: ",
        "\n",
        "(unspecified)",
    )
    .replace("decision: (unspecified)", "decision (unspecified)");
    let line =
        cut(line, "is unavailable: ", "\n", "").replace("is unavailable: ", "is unavailable");
    let line = cut(
        line,
        "could not switch back to CrossOver (",
        ")",
        "switch-failed",
    );
    let line = cut(line, "DXVK setup failed (", ")", "dxvk-failed");
    // `cannot switch engine (<reason>: <detail>)` keeps the reason.
    match line.find("cannot switch engine (") {
        Some(at) => {
            let from = at + "cannot switch engine (".len();
            let close = line[from..].find(')').map_or(line.len(), |i| from + i);
            let reason = line[from..close].split(':').next().unwrap_or_default();
            format!("{}{}{}", &line[..from], reason, &line[close..])
        }
        None => line,
    }
}

/// `settings` without the members that are `false`: the view omits a flag that is off, a recording keeps it
/// (`autoInstallDxvk: false`).
fn without_off_flags(settings: &Value) -> Value {
    let mut out = settings.as_object().cloned().unwrap_or_default();
    out.retain(|_, v| *v != json!(false));
    Value::Object(out)
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// What one replay found.
struct Replayed {
    choice: EngineChoice,
    problems: Vec<String>,
}

/// Runs the engine segment of `case` and holds it to the recording. `problems` is every difference, empty when the Rust
/// did exactly what the TypeScript did.
fn replay(case: &Case) -> Replayed {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let mut step = case.steps().remove(0);
    if case.id == common::BOTTLE_BUSY_CASE {
        step = common::with_bottle_busy_delta(&step);
    }
    scripted.begin(&step);
    let entries = step.rust();
    let (before, after) = engine_segment(&entries).expect("an engine case holds an engine call");
    scripted.trim_recorded(before, after);

    let app_id = step.input()["appId"]
        .as_str()
        .unwrap_or("206060")
        .to_string();
    let bottle = format!("GameLibSteamBridge-{app_id}");
    let ctx = engine_ctx(home.path());
    let engine = ReplayEngine::new(scripted.clone(), ctx.clone());
    let (global, crossover) = recorded_settings_inputs(&entries);
    let settings = ReplaySettings::new(ctx, global, crossover);
    let notices = ReplayNoticePorts::new(scripted.clone(), Catalog::default(), TITLE.to_string())
        .echoing_keys();
    let runners = RunnerRegistry::new();
    let request = EngineRequest {
        app_id: &app_id,
        title: TITLE,
        bottle: &bottle,
        offline: step.input()["offline"].as_bool().unwrap_or(false),
    };

    let choice = block_on(async {
        let choice = select_launch_engine(&engine, &notices, &settings, &runners, &request).await;
        if matches!(choice, EngineChoice::Refused | EngineChoice::Failed(_)) {
            // The caller's half (`gameBridgeLaunch.ts`, 97-10): every refused launch clears the selection once more and
            // closes its status. The recorder's bus holds no status frames, so the frame goes to the renderer only.
            let _ = engine.clear_selection(&app_id).await;
            Frontend::emit(
                &*scripted,
                "gameStatusUpdate",
                json!({ "appName": app_id, "runner": "steam", "status": "done" }),
            );
        }
        choice
    });

    let mut problems = scripted.finish().err().unwrap_or_default();
    let answered = matches!(choice, EngineChoice::Ready(_));
    if Some(answered) != step.result()["answer"].as_bool() {
        problems.push(format!(
            "the recorded answer is {}, the Rust answered {choice:?}",
            step.result()["answer"]
        ));
    }
    let want = owned_logs(&step, &home);
    let got = notices.take_logs();
    if want != got {
        problems.push(format!(
            "log lines: recorded {want:?}, the Rust logged {got:?}"
        ));
    }
    if let EngineChoice::Ready(view) = &choice {
        let launch = recorded(&entries, "steambridge_launch");
        if let Some(launch) = launch.first() {
            let want = without_off_flags(&home.expand(&launch["args"][0]["redistSettings"]));
            let got = without_off_flags(&settings_value(view));
            if want != got {
                problems.push(format!(
                    "settings: recorded {want}, the Rust composed {got}"
                ));
            }
        }
    }
    Replayed { choice, problems }
}

fn engine_cases() -> Vec<Case> {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    cases
        .into_iter()
        .filter(|c| c.tag() == ENGINE_TAG)
        .collect()
}

#[test]
fn the_tracer_chooses_the_built_in_engine_in_rust_from_the_decision_to_the_toast() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let case = cases
        .iter()
        .find(|c| c.id == TRACER)
        .expect("the tracer case is recorded");
    let replayed = replay(case);
    assert!(
        replayed.problems.is_empty(),
        "{}",
        replayed.problems.join("\n")
    );
    let EngineChoice::Ready(view) = replayed.choice else {
        panic!("the tracer launches");
    };
    // The engine is the built-in one in the title's own bottle, with the engine's own environment.
    assert_eq!(view.wine_version.name, "Wine-Staging (fixture)");
    assert_eq!(view.wine_crossover_bottle, "GameLibSteamBridge-206060");
    assert!(view
        .environment_options
        .iter()
        .any(|e| e.key == "WINEDEBUG" && e.value == "-all"));
    report("launch_head engine tracer", 1, 1);
}

#[test]
fn the_family_holds_the_engine_cases_the_floor_names() {
    assert!(engine_cases().len() >= ENGINE_FLOOR);
}

/// Every engine case of the family replays its engine segment: the offline refusal before any decision call, an
/// override that is unavailable, a rejected selection, each prepare refusal (shared bottle, busy bottle, marker newer,
/// CrossOver restore and any other reason), the built-in engine's DXVK failure that continues, and a record the engine
/// rejected that still launches.
#[test]
fn every_builtin_engine_case_replays_through_the_rust_head() {
    let cases = engine_cases();
    let mut failures = Vec::new();
    for case in &cases {
        let replayed = replay(case);
        if !replayed.problems.is_empty() {
            failures.push(format!(
                "{}:\n  {}",
                case.id,
                replayed.problems.join("\n  ")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The test carries its own floor, and the count is the family's: a case the recorder added is replayed, not skipped.
    assert!(
        cases.len() >= ENGINE_FLOOR,
        "{} engine cases, floor {ENGINE_FLOOR}",
        cases.len()
    );
    let (all, _) = load_family(FAMILY).expect("load the launch_head family");
    let tagged = all.iter().filter(|c| c.tag() == ENGINE_TAG).count();
    assert_eq!(cases.len(), tagged);
    report("launch_head engine", cases.len(), ENGINE_FLOOR);
}

/// A refusal answers `Refused` and every ready case answers `Ready`: the answer is read from the recording.
#[test]
fn a_refused_engine_choice_is_refused_and_a_ready_one_is_ready() {
    for case in engine_cases() {
        let replayed = replay(&case);
        let want_ready = case.steps()[0].result()["answer"].as_bool() == Some(true);
        assert_eq!(
            matches!(replayed.choice, EngineChoice::Ready(_)),
            want_ready,
            "{}: {:?}",
            case.id,
            replayed.choice
        );
        assert!(
            !matches!(replayed.choice, EngineChoice::Failed(_)),
            "{}: a recorded case never throws",
            case.id
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The bridge bottle settings
// ---------------------------------------------------------------------------------------------

/// The per-game env the case's own `GamesConfig` entry holds (`readStoredTitleConfig(...).enviromentOptions`).
fn seeded_user_env(home: &FakeHome, app_id: &str) -> Vec<EnvEntry> {
    let path = home.path().join(format!(
        "Library/Application Support/GameLib/GamesConfig/{app_id}.json"
    ));
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let doc: Value = serde_json::from_str(&text).expect("the seeded GamesConfig is JSON");
    serde_json::from_value(doc[app_id]["enviromentOptions"].clone()).unwrap_or_default()
}

/// What the settings composition answers for one recorded launch, held to the `redistSettings` the TypeScript handed the
/// launch op: the bottle settings before the known fixes, with the game's own env folded in.
fn composed_settings(case: &Case) -> Result<(Value, Value), String> {
    let home = FakeHome::for_case(case);
    let step = case.steps().remove(0);
    let entries = step.rust();
    let launch = recorded(&entries, "steambridge_launch")
        .first()
        .map(|e| e["args"][0].clone())
        .ok_or("the case holds no launch")?;
    let app_id = launch["appId"].as_str().ok_or("no app id")?.to_string();
    if recorded(&entries, "engine_bottle_prepare").is_empty() {
        return Err("the case holds no bottle prepare to read the global settings from".into());
    }
    let ctx = engine_ctx(home.path());
    // The selection the engine segment registered: the prepare's `next`, when it is not CrossOver.
    if let Some(next) = recorded(&entries, "engine_bottle_prepare")
        .first()
        .map(|p| home.expand(&p["args"][0]["next"]))
    {
        let selection: EngineSelection =
            serde_json::from_value(next).map_err(|e| format!("the recorded selection: {e}"))?;
        ctx.registry
            .set_engine_selection_quiet(None, &app_id, selection);
    }
    let (global, crossover) = recorded_settings_inputs(&entries);
    // An overlay-on recording names CrossOver's wine under the fake HOME, which a recording holds as `<HOME>`.
    let global = home.expand(&global);
    let crossover = crossover.map(|wine| home.expand(&wine));
    let source = ReplaySettings::new(ctx, global, crossover);
    let view = bridge_bottle_settings(&source, &RunnerRegistry::new(), &app_id)
        .map_err(|word| format!("composing the settings: {word}"))?;
    let folded = with_user_game_env(view, &seeded_user_env(&home, &app_id));
    Ok((
        without_off_flags(&settings_value(&folded)),
        without_off_flags(&home.expand(&launch["redistSettings"])),
    ))
}

/// For every case of the family that reaches the launch op, `bridge_bottle_settings` over the case's seed (the recorded
/// global settings, CrossOver's wine, the registered selection, no runner entry) and the per-game env fold answer the
/// recorded `redistSettings`: the stock arm (CrossOver's wine, the app's bottle), the fallback-engine arm the built-in
/// cases took, the global env kept and the game's own env replacing a same-named entry.
#[test]
fn the_composed_settings_answer_every_recorded_launch_input() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let mut compared = 0;
    let mut failures = Vec::new();
    let mut fallback_arm = 0;
    let mut registered_clone = 0;
    for case in &cases {
        let step = case.steps().remove(0);
        let entries = step.rust();
        let Some(launch) = recorded(&entries, "steambridge_launch").first().cloned() else {
            continue;
        };
        // An overlay clone's launch (97.2-05) runs on the runner the overlay registered, which wins over every arm below:
        // this test composes with no runner entry, and the registry's own settings are held by `golden_overlay_prepare`.
        let wine = &launch["args"][0]["redistSettings"]["wineVersion"]["bin"];
        if wine
            .as_str()
            .is_some_and(|bin| bin.contains("/steam-bridge/overlay/runners/"))
        {
            registered_clone += 1;
            continue;
        }
        match composed_settings(case) {
            Ok((got, want)) if got == want => {
                compared += 1;
                if want["wineVersion"]["type"] == json!("wine") {
                    fallback_arm += 1;
                }
            }
            Ok((got, want)) => {
                failures.push(format!("{}: recorded {want}, composed {got}", case.id))
            }
            Err(why) => failures.push(format!("{}: {why}", case.id)),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        compared >= SETTINGS_FLOOR,
        "only {compared} launch cases were compared"
    );
    assert!(
        fallback_arm >= 2,
        "the fallback-engine arm was held by {fallback_arm} cases"
    );
    assert!(
        registered_clone >= 2,
        "the overlay clone's arm was left to the registry's cases: {registered_clone}"
    );
    report("launch_head settings", compared, SETTINGS_FLOOR);
}

/// A runner registered for the app wins over every recorded arm, and clearing it gives the recorded arm back.
#[test]
fn a_registered_runner_wins_over_the_recorded_arms_and_clearing_it_gives_them_back() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let case = cases
        .iter()
        .find(|c| c.id == TRACER)
        .expect("the tracer case is recorded");
    let home = FakeHome::for_case(case);
    let entries = case.steps().remove(0).rust();
    let ctx = engine_ctx(home.path());
    let next = home.expand(&recorded(&entries, "engine_bottle_prepare")[0]["args"][0]["next"]);
    ctx.registry
        .set_engine_selection_quiet(None, "206060", serde_json::from_value(next).unwrap());
    let (global, crossover) = recorded_settings_inputs(&entries);
    // An overlay-on recording names CrossOver's wine under the fake HOME, which a recording holds as `<HOME>`.
    let global = home.expand(&global);
    let crossover = crossover.map(|wine| home.expand(&wine));
    let source = ReplaySettings::new(ctx, global, crossover);
    let runners = RunnerRegistry::new();
    let before = bridge_bottle_settings(&source, &runners, "206060").unwrap();
    assert_eq!(before.wine_version.name, "Wine-Staging (fixture)");

    let clone: GameSettingsView = serde_json::from_value(json!({
        "wineVersion": { "bin": "/clone/wine", "name": "DRM clone", "type": "crossover", "wineserver": "/clone/ws" },
        "wineCrossoverBottle": "GameLibSteamBridge-206060",
        "enviromentOptions": [{ "key": "CX_ENV", "value": "x" }],
    }))
    .unwrap();
    runners.set(
        "206060",
        RunnerEntry {
            kind: RunnerKind::Overlay,
            settings: clone,
        },
    );
    let during = bridge_bottle_settings(&source, &runners, "206060").unwrap();
    assert_eq!(during.wine_version.name, "DRM clone");
    assert_eq!(during.environment_options[0].key, "CX_ENV");
    // The other apps keep the recorded arm.
    assert!(
        bridge_bottle_settings(&source, &runners, "3410180")
            .unwrap()
            .wine_version
            .name
            != "DRM clone"
    );

    assert!(runners.clear("206060"));
    let after = bridge_bottle_settings(&source, &runners, "206060").unwrap();
    assert_eq!(after.wine_version.name, before.wine_version.name);
}
