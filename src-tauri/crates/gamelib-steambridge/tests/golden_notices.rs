//! The notices family (97-02) replayed through the Rust head's notices (`head::notices`, 97-08), held to the TypeScript
//! goldens `steamBridgeNotices.oracle.test.ts` recorded from `bridgeLaunchNotices.ts`, `gameEngineDialogs.ts` and
//! `bridgeDirectLaunchOutcome.ts`.
//!
//! **What a recorded step is.** One notice function over the head rig, and everything it did: the frames (`emits`,
//! `bus`), the toasts (`notifies`), the `steampoll_next_notice_seq` call (`rust`), the window raises, the display acks
//! the dialog tracked and how the case settled them, the stored `.bridge` record after the step and every log line, in
//! call order.
//!
//! **How a step is held.** The Rust function runs over [`ReplayNoticePorts`] (`tests/head_ports`) and a one-document
//! `steam_metadata` store seeded from the case. [`Scripted::finish`] holds the frames and the toasts to the recording;
//! this file holds the stored `.bridge` record, the answer and the log lines. Each case runs twice: over the empty
//! catalogue (every copy is its inline English default) and over the shipped English one (what the recorder read), so
//! a default that drifted from `public/locales/en` fails here.
//!
//! **Named deltas** (only the first changes a word a player reads):
//! - *A busy bottle is not a shared bottle* (95 IN-05, quick 261223-ib9, `notices/deltas.json`, [`DELTAS`]): the DRM
//!   switch text for `bottle-busy` recorded the shared-bottle body and tag, which told the player to reinstall. The
//!   replay puts the bottle-busy ones in a clone of the recorded step before the compare.
//! - *No fabricated entry.* The TypeScript's writer made a minimal `steam_metadata` entry for an app that had none and
//!   logged a line saying so; the Rust never creates one (the library owner does, Pitfall 5). The replay seeds the same
//!   minimal entry, so the stored record compares, and the one recorded line is dropped from the expectation.
//! - *The counter's refusal word.* A failed `steampoll_next_notice_seq` read was a JavaScript `Error`, so the recorded
//!   warning prints `Error: <reason>`; the Rust prints `<reason>`. [`rust_line_of`] turns the recorded line into the
//!   Rust one, never the other way.
//!
//! **Not recorded.** The `steamBridgeSetupRequired` frame and the `alreadyLaunching` toast are in no case of this
//! family; `head::notices` holds them with unit tests against the TypeScript's frame shape (`gameBridgeLaunch.ts`).

mod common;
mod head_ports;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::notices::{
    drm_switch_refusal_text, is_direct_launch_early_exit, notify_bridge_limited,
    notify_crossover_required, notify_drm_mode_failed, push_direct_launch_notice,
    report_direct_launch_early_exit, send_launch_done, show_engine_dialog, CrossoverRequiredKind,
    DirectLaunchKind, DirectLaunchNotice, DrmStep, PreflightKind,
};
use gamelib_steambridge::head::ports::AckResult;
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steambridge::verdict::{BridgeVerdict, ScanArch, ScanStatus, ScanVerdict};
use head_ports::ReplayNoticePorts;
use serde_json::{json, Map, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorder's own case
/// floor (`NOTICES_FLOOR` in the oracle) is the recorded count. 38 were recorded; the started-line case went with its unused
/// function (97 IN-03).
const NOTICES_FLOOR: usize = 37;

const FAMILY: &str = "notices";

/// The app every case runs for (`HEAD_APP` of the head rig).
const APP: &str = "206060";

/// The tracer: the first launch of a game whose helper stubbed interfaces.
const TRACER: &str = "notices--limited-first-launch-stubbed-interfaces-notifies";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

/// The `steam_metadata` document of one case, in memory: the one store the notices write (`.bridge`).
struct MemStore {
    entries: Mutex<Map<String, Value>>,
}

impl MemStore {
    /// The case's seeded document, plus the minimal entry the TypeScript's writer would have made for [`APP`].
    fn seeded(case: &Case) -> MemStore {
        let mut entries = case
            .seed_stores()
            .get(common::METADATA_STORE)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        entries
            .entry(APP.to_string())
            .or_insert_with(|| json!({ "art_cover": "", "art_square": "", "extra": {} }));
        MemStore {
            entries: Mutex::new(entries),
        }
    }
}

impl BridgeStore for MemStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        locked(&self.entries)
            .get(app_id)?
            .get("bridge")
            .filter(|v| !v.is_null())
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut entries = locked(&self.entries);
        let Some(Value::Object(entry)) = entries.get_mut(app_id) else {
            return Ok(false);
        };
        match record {
            Some(record) => {
                entry.insert("bridge".to_string(), record);
            }
            None => {
                entry.remove("bridge");
            }
        }
        Ok(true)
    }
}

/// The two catalogues every case runs over.
fn catalogs() -> [(&'static str, Catalog); 2] {
    let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    [
        ("the inline defaults", Catalog::default()),
        (
            "the shipped English catalogue",
            Catalog::load(&locales, "en"),
        ),
    ]
}

/// The verdict the recorder handed `maybeNotifyBridgeLimited`: only the members the notice reads (the TypeScript passed
/// it unchecked, so a partial `scan` is what a recording holds). `null` is no verdict.
fn verdict_of(raw: &Value) -> Option<BridgeVerdict> {
    let object = raw.as_object()?;
    let mut verdict = BridgeVerdict::default();
    if let Some(scan) = object.get("scan") {
        verdict.scan = Some(ScanVerdict {
            status: ScanStatus::Clean,
            arch: ScanArch::X64,
            missing_symbols: Vec::new(),
            interface_versions: Map::new(),
            stubbed_interfaces: scan["stubbedInterfaces"]
                .as_array()
                .map(|names| {
                    names
                        .iter()
                        .filter_map(|n| n.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            shim_export_set_version: String::new(),
            scanned_at: String::new(),
            drm_wrapper: None,
            managed_scan: None,
            original_fingerprints: None,
            missing_imports: None,
            missing_imports_notice_shown: None,
        });
    }
    verdict.limited_notice_shown = object.get("limitedNoticeShown").and_then(Value::as_bool);
    verdict.identity_fallback = object.get("identityFallback").and_then(Value::as_bool);
    Some(verdict)
}

/// A recorded line as the Rust writes it. The one delta: the TypeScript's failed counter read was an `Error`, whose text
/// the warning printed after `Error: `; Rust carries the refusal word itself, with no wrapper to name.
fn rust_line_of(line: &str) -> String {
    if line.starts_with("SteamGame: notice seq read failed for appId ") {
        line.replacen(": Error: ", ": ", 1)
    } else {
        line.to_string()
    }
}

/// The recorded log lines as the Rust writes them (the named deltas applied to the recording, never to the Rust).
fn want_logs(step: &Step) -> Vec<(String, String)> {
    step.result()["logs"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|l| {
                    (
                        l["level"].as_str().unwrap_or_default().to_string(),
                        rust_line_of(l["message"].as_str().unwrap_or_default()),
                    )
                })
                // The fabricated-entry line (see the module doc): the Rust never creates the entry.
                .filter(|(_, line)| {
                    !(line.starts_with("bridgeVerdict: appId ")
                        && line.contains("no metadata entry exists yet"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The word a recorded input names, as the enum the Rust function takes; `Err` is a recording this file cannot read.
fn drm_step_of(input: &Value) -> Result<DrmStep, String> {
    let word = input["step"].as_str().unwrap_or_default();
    DrmStep::from_wire(word).ok_or_else(|| format!("the recorded DRM step {word:?} is not a step"))
}

/// Runs one step's notice over the ports and answers what it answered; `Err` names a step this file cannot replay.
fn run_step(step: &Step, ports: &ReplayNoticePorts, store: &MemStore) -> Result<Value, String> {
    let input = step.input();
    match step.op() {
        "limited" => {
            let verdict = verdict_of(&input["verdict"]);
            notify_bridge_limited(
                ports,
                store,
                APP,
                verdict.as_ref(),
                input["identityFallback"].as_bool().unwrap_or(false),
                // The recording predates the cloud download (261230-vn4): no launch of it had cloud on.
                false,
            );
            Ok(Value::Null)
        }
        "drmFailed" => {
            notify_drm_mode_failed(
                ports,
                APP,
                drm_step_of(input)?,
                input["cause"].as_str().unwrap_or_default(),
            );
            Ok(Value::Null)
        }
        "crossoverRequired" => {
            let kind = match input["kind"].as_str() {
                Some("drm") => CrossoverRequiredKind::Drm,
                Some("bottled") => CrossoverRequiredKind::Bottled,
                other => return Err(format!("the recorded kind {other:?} is not a kind")),
            };
            // The game's own title is the toast's (`getGameInfo().title`): the seed does not hold it, the recording names it.
            let title = step.notifies().first().map_or_else(String::new, |n| {
                n["title"].as_str().unwrap_or_default().to_string()
            });
            notify_crossover_required(
                ports,
                APP,
                &title,
                kind,
                PreflightKind::from_wire(input["preflight"].as_str().unwrap_or_default()),
            );
            Ok(Value::Null)
        }
        "launchDone" => {
            send_launch_done(ports, APP);
            Ok(Value::Null)
        }
        "engineDialog" => {
            show_engine_dialog(
                ports,
                APP,
                input["title"].as_str().unwrap_or_default(),
                input["body"].as_str().unwrap_or_default(),
                input["tag"].as_str().unwrap_or_default(),
            );
            Ok(Value::Null)
        }
        "refusalText" => {
            let (body, tag) = drm_switch_refusal_text(
                ports,
                input["reason"].as_str().unwrap_or_default(),
                input["title"].as_str().unwrap_or_default(),
            );
            Ok(json!({ "body": body, "tag": tag }))
        }
        "directNotice" => {
            let notice = match input["kind"].as_str() {
                Some("direct-launch-failed") => DirectLaunchNotice::Failed,
                Some("direct-launch-needs-steam") => DirectLaunchNotice::NeedsSteam,
                other => return Err(format!("the recorded notice {other:?} is not a notice")),
            };
            push_direct_launch_notice(ports, APP, notice);
            Ok(Value::Null)
        }
        "earlyExit" => {
            let kind = direct_kind_of(input)?;
            report_direct_launch_early_exit(
                ports,
                APP,
                kind,
                input["elapsedMs"].as_u64().unwrap_or_default(),
            );
            Ok(Value::Null)
        }
        "earlyExitCheck" => {
            // The recorder spells a number as a string, so `NaN` and `Infinity` survive the JSON.
            let number = |key: &str| input[key].as_str().unwrap_or_default().parse::<f64>();
            let (Ok(started), Ok(stopped)) = (number("startedAt"), number("stoppedAt")) else {
                return Err("the recorded span is not a number".to_string());
            };
            Ok(json!(is_direct_launch_early_exit(started, stopped)))
        }
        other => Err(format!("the op {other} is not replayed here")),
    }
}

fn direct_kind_of(input: &Value) -> Result<DirectLaunchKind, String> {
    match input["kind"].as_str() {
        Some("bridge") => Ok(DirectLaunchKind::Bridge),
        Some("mac-native") => Ok(DirectLaunchKind::MacNative),
        other => Err(format!("the recorded route {other:?} is not a route")),
    }
}

/// The title the library holds for the case's app: the recording names it in the notice frame it pushed (the seed's
/// library is `null`, the recorder seeded it through the library state). Empty when no frame names one.
fn library_title_of(case: &Case) -> String {
    case.steps()
        .iter()
        .flat_map(Step::emits)
        .filter(|e| e["channel"] == "steamRequestNotice")
        .find_map(|e| e["args"][0]["title"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Settles the acks the dialog tracked as the case settled them (`result.acks`), after the step: the recorder's
/// `confirmed` is 120 ms, its `unconfirmed` the table's 15 s, and a `pending` ack never settles. The ids the Rust
/// tracked must be the recorded ones, in order.
fn settle_acks(step: &Step, ports: &ReplayNoticePorts) -> Vec<String> {
    let mut problems = Vec::new();
    let recorded: Vec<(String, String)> = step.result()["acks"]
        .as_array()
        .map(|acks| {
            acks.iter()
                .map(|a| {
                    (
                        a["ackId"].as_str().unwrap_or_default().to_string(),
                        a["outcome"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let tracked: Vec<String> = ports.pending_acks().into_iter().map(|(id, _)| id).collect();
    let want: Vec<String> = recorded.iter().map(|(id, _)| id.clone()).collect();
    if tracked != want {
        problems.push(format!(
            "acks: recorded {want:?}, the Rust tracked {tracked:?}"
        ));
    }
    for (id, outcome) in &recorded {
        let result = match outcome.as_str() {
            "confirmed" => AckResult::Confirmed { elapsed_ms: 120 },
            "unconfirmed" => AckResult::Unconfirmed { timeout_ms: 15_000 },
            "pending" => continue,
            other => {
                problems.push(format!(
                    "the recorded ack outcome {other:?} is not an outcome"
                ));
                continue;
            }
        };
        ports.settle(id, result);
    }
    ports.drop_pending();
    problems
}

/// One step: the problems found, each naming what differs from the recording.
fn replay_step(
    step: &Step,
    scripted: &Scripted,
    ports: &ReplayNoticePorts,
    store: &MemStore,
) -> Vec<String> {
    let mut problems = Vec::new();
    scripted.begin(step);
    let result = step.result();
    match run_step(step, ports, store) {
        Ok(answer) => {
            if answer != result["answer"] {
                problems.push(format!(
                    "answer: recorded {}, the Rust answered {answer}",
                    result["answer"]
                ));
            }
        }
        Err(why) => problems.push(why),
    }
    let record = store.bridge_record(APP).unwrap_or(Value::Null);
    if record != result["bridgeRecord"] {
        problems.push(format!(
            "bridgeRecord: recorded {}, the Rust stored {record}",
            result["bridgeRecord"]
        ));
    }
    let raised = u64::from(ports.take_raises());
    if Some(raised) != result["windowRaises"].as_u64() {
        problems.push(format!(
            "windowRaises: recorded {}, the Rust raised {raised}",
            result["windowRaises"]
        ));
    }
    // The acks settle after the step, as the recorder settled them, so their lines come last.
    problems.extend(settle_acks(step, ports));
    let want = want_logs(step);
    let got = ports.take_logs();
    if got != want {
        problems.push(format!("logs: recorded {want:?}, the Rust logged {got:?}"));
    }
    if let Err(more) = scripted.finish() {
        problems.extend(more);
    }
    problems
}

/// The cases the Rust differs from on purpose (module doc); `deltas.json` names exactly these.
const DELTAS: [&str; 1] = ["notices--drm-switch-refusal-texts"];

/// Whether `step` is the recorded DRM switch text of a busy bottle.
fn is_bottle_busy_text(step: &Step) -> bool {
    step.op() == "refusalText" && step.input()["reason"] == "bottle-busy"
}

/// The step the replay is held to: the recorded one, or for a [`DELTAS`] case a clone with the difference applied.
fn with_delta(case: &Case, step: Step) -> Step {
    if !DELTAS.contains(&case.id.as_str()) || !is_bottle_busy_text(&step) {
        return step;
    }
    let mut value = step.value.clone();
    let answer = &mut value["result"]["answer"];
    assert_eq!(
        answer["tag"], "engine-shared-bottle",
        "{}: the recording no longer holds what this delta changes",
        case.id
    );
    answer["body"] = json!("Another game is running in this game's bottle, so GameLib can't switch its engine now. Quit the other game, then try again.");
    answer["tag"] = json!("engine-bottle-busy");
    Step { value }
}

/// Replays every step of one case over `catalog`; the problems found, each naming its step.
fn replay_case(case: &Case, catalog: Catalog) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ports = ReplayNoticePorts::new(Arc::clone(&scripted), catalog, library_title_of(case));
    let store = MemStore::seeded(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps().into_iter().enumerate() {
        let step = with_delta(case, step);
        problems.extend(
            replay_step(&step, &scripted, &ports, &store)
                .into_iter()
                .map(|p| format!("{} step {index} ({}): {p}", case.id, step.op())),
        );
    }
    problems
}

/// Every case over both catalogues.
fn replay_everywhere(case: &Case) -> Vec<String> {
    catalogs()
        .into_iter()
        .flat_map(|(name, catalog)| {
            replay_case(case, catalog)
                .into_iter()
                .map(move |p| format!("[{name}] {p}"))
        })
        .collect()
}

fn family() -> (Vec<Case>, common::Manifest) {
    let (cases, manifest) = load_family(FAMILY).expect("the notices family loads");
    assert!(
        manifest.count >= NOTICES_FLOOR && manifest.floor >= NOTICES_FLOOR,
        "the family holds {} cases (manifest floor {}), below this test's floor {NOTICES_FLOOR}",
        manifest.count,
        manifest.floor
    );
    (cases, manifest)
}

fn case_named<'a>(cases: &'a [Case], id: &str) -> &'a Case {
    cases
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("the family holds no case {id}"))
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

/// The tracer: the limited-features notice end to end, from the verdict through the writers, the toast and the log
/// line. `identityFallback` is written, the toast carries the recorded title and body, `limitedNoticeShown` is written
/// after it, and the recorded `[bridge-notice]` line is the one logged.
#[test]
fn the_limited_notice_runs_end_to_end_in_rust() {
    let (cases, _) = family();
    let case = case_named(&cases, TRACER);
    let problems = replay_everywhere(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    let step = &case.steps()[0];
    assert_eq!(
        step.notifies(),
        [json!({
            "title": "Some Steam features are limited",
            "body": "Achievements and cloud saves do not sync for this game via the bridge.",
        })]
    );
    assert_eq!(
        step.result()["bridgeRecord"],
        json!({ "identityFallback": false, "limitedNoticeShown": true })
    );
}

/// The idempotency edge: a second call on the same profile writes `identityFallback`, logs, and notifies nothing.
#[test]
fn the_limited_notice_is_shown_once_per_game_and_logged_every_time() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "notices--limited-notice-shown-once-per-game-logged-every-time",
    );
    let problems = replay_everywhere(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let steps = case.steps();
    assert_eq!(steps[0].notifies().len(), 1);
    assert!(steps[1].notifies().is_empty());
    assert_eq!(steps[1].result()["logs"].as_array().map(Vec::len), Some(1));
}

/// A clean verdict logs nothing and notifies nothing, and a stale fallback flag is cleared by it.
#[test]
fn a_clean_verdict_logs_and_notifies_nothing_and_clears_a_stale_fallback() {
    let (cases, _) = family();
    for id in [
        "notices--limited-clean-verdict-notifies-nothing",
        "notices--limited-clean-verdict-clears-a-stale-identity-fallback",
    ] {
        let case = case_named(&cases, id);
        let problems = replay_everywhere(case);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        for step in case.steps() {
            assert!(step.notifies().is_empty());
        }
    }
}

/// Every recorded case replays at the floor, over both catalogues: every notice's copy, frames, toasts, window raises,
/// display acks, stored record and log lines. The count is held by the loader (no vacuous pass) and by this test's own
/// floor.
#[test]
fn every_notices_case_replays_through_the_rust_head() {
    let (cases, manifest) = family();
    let mut problems = Vec::new();
    for case in &cases {
        problems.extend(replay_everywhere(case));
    }
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert!(
        cases.len() >= NOTICES_FLOOR,
        "replayed {} cases, below the floor {NOTICES_FLOOR}",
        cases.len()
    );
    report(FAMILY, cases.len(), manifest.floor);
}

/// `notices/deltas.json` names exactly [`DELTAS`], each with a reason, and they are the cases that recorded a busy
/// bottle's DRM switch text.
#[test]
fn deltas_json_names_exactly_the_deltas_table() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(FAMILY)
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("notices/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let named: BTreeSet<&str> = deltas.keys().map(String::as_str).collect();
    let table: BTreeSet<&str> = DELTAS.iter().copied().collect();
    assert_eq!(named, table, "deltas.json names exactly DELTAS");
    let (cases, _) = family();
    let computed: BTreeSet<&str> = cases
        .iter()
        .filter(|case| case.steps().iter().any(is_bottle_busy_text))
        .map(|case| case.id.as_str())
        .collect();
    assert_eq!(computed, table, "DELTAS is the set the recordings compute");
    for (name, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{name} carries a reason"
        );
    }
}

/// Each of the nine DRM steps has its own case: the body names the step's sentence and the unescaped
/// `Details: <cause>`, the latch claims `<appId>|<step>` once (the second call logs only), and the main window is raised
/// once for the dialog.
#[test]
fn every_drm_step_has_its_own_case_and_claims_once() {
    let (cases, _) = family();
    for step in DrmStep::ALL {
        let case = case_named(&cases, &format!("notices--drm-step-{}", step.as_str()));
        let problems = replay_everywhere(case);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        let steps = case.steps();
        assert_eq!(steps.len(), 2, "{}", case.id);
        assert_eq!(steps[0].notifies().len(), 1);
        assert!(
            steps[1].notifies().is_empty(),
            "the second call claims nothing"
        );
        assert_eq!(steps[0].result()["windowRaises"], 1);
        assert_eq!(steps[1].result()["windowRaises"], 0);
    }
}

/// A DRM cause reaches the log as one bounded, whitespace-free token and the body as handed in: the replay of the
/// recorded hostile cause (newline, tab, a forged `[bridge-drm]` prefix, 200 more characters).
#[test]
fn a_hostile_cause_is_one_token_in_the_log_and_verbatim_in_the_body() {
    let (cases, _) = family();
    let case = case_named(&cases, "notices--drm-cause-is-normalised-and-tokenised");
    let problems = replay_everywhere(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let step = &case.steps()[0];
    let cause = step.input()["cause"].as_str().unwrap();
    assert!(cause.contains('\n') && cause.contains('\t'));
    let body = step.notifies()[0]["body"].as_str().unwrap().to_string();
    assert!(body.ends_with(&format!("Details: {cause}")));
    let line = step.result()["logs"][0]["message"].as_str().unwrap();
    let token = line.split("cause=").nth(1).unwrap();
    assert!(!token.contains(char::is_whitespace), "{token}");
}

/// CrossOver required: each of drm and bottled over each of expired, broken and missing, its copy and its tag.
#[test]
fn crossover_required_replays_for_both_launches_and_every_preflight() {
    let (cases, _) = family();
    for kind in ["drm", "bottled"] {
        for pre in ["expired", "broken", "missing"] {
            let case = case_named(&cases, &format!("notices--crossover-required-{kind}-{pre}"));
            let problems = replay_everywhere(case);
            assert!(problems.is_empty(), "{}", problems.join("\n"));
        }
    }
}

/// The direct-launch notices: the counter's seq when it answers, and the local midpoint when it cannot (a failure
/// notice must still reach the player), each with its recorded warning.
#[test]
fn the_direct_launch_notice_survives_an_unreadable_counter() {
    let (cases, _) = family();
    for id in [
        "notices--direct-launch-notice-failed",
        "notices--direct-launch-notice-without-a-library-title",
        "notices--direct-launch-notice-seq-unavailable-uses-the-local-fallback",
        "notices--direct-launch-notice-seq-not-a-number-uses-the-local-fallback",
        "notices--direct-launch-early-exit-pushes-the-needs-steam-notice",
        "notices--direct-launch-early-exit-window-boundaries",
    ] {
        let problems = replay_everywhere(case_named(&cases, id));
        assert!(problems.is_empty(), "{id}: {}", problems.join("\n"));
    }
}

/// The engine dialog keeps markup in the title and the body: both are plain text (a toast and a `MESSAGE` frame).
#[test]
fn the_engine_dialog_places_markup_unescaped() {
    let (cases, _) = family();
    for id in [
        "notices--engine-dialog-download-failed",
        "notices--engine-dialog-unconfirmed-keeps-markup-in-the-body",
        "notices--drm-switch-refusal-texts",
        "notices--launch-done-sends-the-done-status-each-time",
    ] {
        let problems = replay_everywhere(case_named(&cases, id));
        assert!(problems.is_empty(), "{id}: {}", problems.join("\n"));
    }
}
