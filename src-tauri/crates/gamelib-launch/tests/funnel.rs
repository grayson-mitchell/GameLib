//! The Rust replay of `golden/funnel` (88.3-01 recorded it from the real TypeScript funnel): `run_launch` over
//! each case, with recording managers, shell and steps, a recording log sink and a recording frontend emitter,
//! every one writing to one shared tape, so the order across them is part of what is compared.
//!
//! **Every case replays** (88.3-04 replayed the tracer, 88.3-05 the other 58): a case's scenario is the INPUT of
//! the TS recorder (what each collaborator answered), and here it scripts the Rust doubles the same way; the
//! golden is whatever the TS did with it, and the Rust funnel has to do the same in the same order.
//!
//! **Documented differences** (`deltas.json`, each used by at least one case or the replay fails, and every
//! difference the replay applies is documented there):
//! - `events-bus-emit`: the TS emitted every `gameStatusUpdate` on the backend bus too, which nothing listens to;
//!   the Rust funnel emits the frontend message only, so the `bus` events are dropped from the golden.
//! - `reads-folded-into-launch-facts`: the TS recorder listed the play marker and each read of `getSettings`,
//!   `config.getSettings` and `gameConfigs.get(app).getSettings`; the Rust funnel makes one `launch_facts` call
//!   for all of them, which is not an event of the golden, so those kinds are dropped from it.
//! - `rejection-text-is-a-fixed-word`: a launch the TS rejected with the collaborator's message answers
//!   `launch:<what>:<word>` in Rust (T-88.2-14, T-88.3-09), so a rejected Play compares as "rejected".
//! - `recent-game-warning-text`: the TS warning printed its two arguments (`Recording recent game failed:`,
//!   `Error: <reason>`); the Rust line is one string with the fixed reason.
//! - `warning-prefix-is-an-options-object`: the TS passed the playtime-skip warning's prefix as an options
//!   object (`{ prefix: 'Backend' }`), which the logger reads as the prefix; the recorder kept the argument.
//! - `hook-error-lines-are-the-managers`: the TS funnel wrote the error lines around a rejected `syncSaves` and
//!   `game.launch` itself, with the error text; in Rust the TS handler behind the hook writes them (no error text
//!   crosses into Rust), so the replay's recording hooks write them to the tape.
//! - `release-warning-is-a-fixed-word`: the TS warning for an engine release that failed printed
//!   `String(error)`; the Rust line carries the fixed word of the step (`rejected`).
//! - `wine-check-failure-ends-like-an-engine-step-failure`: the TS let a rejected Wine check escape with nothing
//!   released; the Rust funnel ends it like a failed engine step (quick 261128-dt7), so the golden case whose
//!   check rejects gains the four release events of the engine-throws golden.
//! - `before-script-failure-ends-the-launch`: the TS let a before script that could not be started escape after the
//!   engine release, with the blocker held, no `done` and the log open; Rust ends it like a failed engine step
//!   (quick 261128-dt8), so the one golden case that stops at its before script gains the release tail.
//! - `after-script-failure-runs-the-tail`: the TS let an after script that could not be started skip the log's end
//!   and the whole tail; Rust logs a warning and runs it (quick 261128-dt9), so the replay gives the one case that
//!   stops there the warning, `End of log`, the tail of `funnel--engine-skip-wine-check-runs` and its `done`.
//! - `gog-playtime-failure-runs-the-tail`: the TS let a GOG playtime post that failed skip the recent-game write, the
//!   upload and `done`; Rust logs a warning and runs them (quick 261128-dta), so the replay gives the one case that
//!   stops there the warning, the tail of `funnel--gog-playtime-posted` and its `done`.
//! - `save-upload-sends-no-first-done`: quick 261128-dtb made the funnel announce the save upload with
//!   `syncing-saves` alone, so the replay drops the `done` the TS sent right before it from the seven cases with
//!   the upload.
//! - `total-played-rounds-to-the-nearest-minute`: quick 261128-dtc made the stored total round the session to the
//!   nearest minute where the TS floored it, so the replay checks each recorded `totalPlayed` is the floor, then
//!   compares the rounded value.
//!
//! The play-time writes (`tsStore`) and the runs-for-me write are compared in order with the rest: the store
//! host's change listener writes them to the tape, and every other recorder waits for the host's queue to drain
//! before it writes its own event.
//!
//! Three tests script a failure the TS recorder never reached (a Wine check, a wine-settings write and a
//! bottle-wine persist that fail). Quick 261128-dt7 made those end the way the engine step's failure does, so each
//! is compared against the golden's own prefix and the engine-throws release tail. These are not golden cases and
//! use no delta. One more test scripts a rejected GOG playtime post over `funnel--pairwise-05` to show the save upload
//! still runs, compared against that golden's own tail. Two more give the save download, the engine step and the
//! before script wall time through `preLaunchMs` over `funnel--pairwise-05`: one shows the play time counts from the
//! launch hook (quick 261128-dtc), the other that the GOG post does too. Both compare against that golden. Two tests (quick 261128-dtd) pin that the game's settings own `verboseLogs`: one
//! sets the TS recorder's second store against them in both directions over the tracer, the other checks that no
//! recorded case has the two disagree, which is why the decision needs no delta.
//!
//! A count floor lives here next to the replay, so editing the JSON alone cannot lower the bar.

mod common;

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use gamelib_engine::ctx::Platform;
use gamelib_launch::funnel::shell::testing::RecordingShell;
use gamelib_launch::funnel::steps::testing::RecordingSteps;
use gamelib_launch::funnel::testing::Tape;
use gamelib_launch::funnel::{run::run_launch, FunnelHost, LaunchParams};
use gamelib_launch::hooks::testing::RecordingHooks;
use gamelib_launch::hooks::{HookError, LaunchFacts, LaunchHookReply};
use gamelib_launch::prepare::dialogs::testing::ScriptedDialogs;
use gamelib_launch::runner::script::{SCRIPT_MISSING, SCRIPT_STOPPED};
use gamelib_launch::runner::RunnerName;
use serde_json::{json, Value};

use common::funnel_rig::{settle_store, FunnelRig};
use common::{fixtures, lock, read_json};

/// The cases this file replays: every case of `golden/funnel`. A later edit may raise this, never lower it.
const FUNNEL_FLOOR: usize = 59;

/// The tracer.
const TRACER: &str = "funnel--native-legendary-plain";

/// The recorded case whose scenario matches `funnel--after-script-rejects` in every fact the tail reads, so its tail
/// is the tail that case now runs (quick 261128-dt9).
const FULL_TAIL_CASE: &str = "funnel--engine-skip-wine-check-runs";

/// The recorded case whose scenario differs from `funnel--gog-playtime-post-rejects` only in the post's answer, so its
/// events after the post are the tail that case now runs (quick 261128-dta).
const GOG_POSTED_CASE: &str = "funnel--gog-playtime-posted";

/// The per-game log's closing line.
const END_OF_LOG: &str = "============= End of log =============";

fn golden_dir() -> std::path::PathBuf {
    fixtures().join("golden/funnel")
}

fn cases() -> Vec<Value> {
    match read_json(&golden_dir().join("cases.json")) {
        Value::Array(cases) => cases,
        other => panic!("cases.json is not a list: {other}"),
    }
}

fn case_id(case: &Value) -> String {
    case["id"].as_str().expect("a case has an id").to_string()
}

fn runner_of(name: &str) -> RunnerName {
    match name {
        "legendary" => RunnerName::Legendary,
        "gog" => RunnerName::Gog,
        "nile" => RunnerName::Nile,
        "sideload" => RunnerName::Sideload,
        "steam" => RunnerName::Steam,
        other => panic!("unknown runner {other}"),
    }
}

/// The deltas a replay applied, by name: the test that every documented delta is used reads this.
type Used = Arc<Mutex<BTreeSet<&'static str>>>;

/// A scripted collaborator answer as the TS recorder read it: `{ resolves }` or `{ rejects }`.
fn answer_of(scripted: &Value) -> Result<Value, String> {
    match scripted.get("rejects").and_then(Value::as_str) {
        Some(message) => Err(message.to_string()),
        None => Ok(scripted["resolves"].clone()),
    }
}

/// A Rust channel's scripted answers: one for every call, or a sequence whose nth entry answers the nth call. A
/// channel the scenario does not list rejects by name, as the TS recorder's did.
fn answers_of(rust: &Value, channel: &str) -> Vec<Result<Value, String>> {
    match rust.get(channel) {
        None => vec![Err(format!(
            "funnel trace: unscripted rust channel \"{channel}\""
        ))],
        Some(scripted) => match scripted.get("sequence").and_then(Value::as_array) {
            Some(sequence) => sequence.iter().map(answer_of).collect(),
            None => vec![answer_of(scripted)],
        },
    }
}

/// The result of one replayed case: what the Plays answered and what the recorders saw, in order.
struct Replay {
    plays: Vec<Value>,
    events: Vec<Value>,
}

fn replay(case: &Value, used: &Used) -> Replay {
    replay_with(case, used, |hooks| hooks)
}

/// The tape the hooks and the steps write to. Without `preLaunchMs` it is the rig's tape itself. With it, each event is
/// forwarded to the rig's tape and then costs the fake clock the time the scenario gives that pre-launch work.
fn timed_tape(rig: &FunnelRig, costs: Option<&Value>) -> Tape {
    let Some(costs) = costs.cloned() else {
        return rig.tape.clone();
    };
    let tape = rig.tape.clone();
    let clock = Arc::clone(&rig.clock);
    Arc::new(move |event: Value| {
        let cost = pre_launch_cost(&costs, &event);
        tape(event);
        clock.0.fetch_add(cost, Ordering::SeqCst);
    })
}

/// What an event costs the fake clock: the save download (a `syncSaves` hook whose first argument is
/// `--skip-upload`), the engine step, and the before script. A key the scenario leaves out costs nothing.
fn pre_launch_cost(costs: &Value, event: &Value) -> u64 {
    let key = match event["kind"].as_str() {
        Some("hook") if event["hook"] == "syncSaves" && event["args"][0] == "--skip-upload" => {
            "savesDownload"
        }
        Some("rust") if event["channel"] == "engine_launch_select" => "engineStep",
        Some("script") if event["when"] == "before" => "beforeScript",
        _ => return 0,
    };
    costs[key].as_u64().unwrap_or(0)
}

/// `replay`, with `adjust` applied to the recording hooks just before they are installed.
///
/// `preLaunchMs` is never in `cases.json`. A test adds it in memory to give the save download, the engine step and
/// the before script wall time on the fake clock, which the TS recorder's clock never had (quick 261128-dtc).
fn replay_with(
    case: &Value,
    used: &Used,
    adjust: impl FnOnce(RecordingHooks) -> RecordingHooks,
) -> Replay {
    replay_asking(case, used, adjust, None)
}

/// `replay_with`, with a dialog source on the context when `dialogs` is given (the missing-script question).
fn replay_asking(
    case: &Value,
    used: &Used,
    adjust: impl FnOnce(RecordingHooks) -> RecordingHooks,
    dialogs: Option<Arc<ScriptedDialogs>>,
) -> Replay {
    let s = &case["scenario"];
    let runner = runner_of(s["runner"].as_str().unwrap());
    let app_name = s["appName"].as_str().unwrap().to_string();
    let title = s["title"].as_str().unwrap().to_string();
    let platform = match s["platform"].as_str().unwrap() {
        "mac" => Platform::Mac,
        "windows" => Platform::Windows,
        _ => Platform::Linux,
    };

    let rig = FunnelRig::new();
    if s["tsStore"]["hasApp"].as_bool().unwrap() {
        rig.seed_total_played(&app_name, &s["tsStore"]["totalPlayed"]);
    }
    rig.listen_to_play_time();
    let tape = timed_tape(&rig, s.get("preLaunchMs"));

    // `game.getGameInfo()`: the install folder is named in the fake HOME, present or absent as the scenario says.
    let mut install = serde_json::Map::new();
    match s["installPath"].as_str().unwrap() {
        "none" => {}
        which => {
            let folder = rig.home.root().join("Games").join(&app_name);
            if which == "present" {
                std::fs::create_dir_all(&folder).unwrap();
            }
            install.insert("install_path".into(), json!(folder.to_string_lossy()));
        }
    }
    if let Some(platform) = s.get("installPlatform") {
        install.insert("platform".into(), platform.clone());
    }
    // What the managers answer: the TS `getGameInfo`, `getSettings`, `isNative` and the global settings.
    let facts: LaunchFacts = serde_json::from_value(json!({
        "gameInfo": {
            "app_name": app_name,
            "runner": runner.as_str(),
            "title": title,
            "install": install,
        },
        "settings": s["gameSettings"],
        "isNative": s["native"],
        "global": s["globalSettings"],
        "cliNoGui": s["isCLINoGui"],
    }))
    .expect("the scenario reads as launch facts");

    // `game.launch` takes `sessionMs` of wall time, and answers `true`, `false` or rejects.
    let session_ms = s["sessionMs"].as_u64().unwrap();
    let mut hooks = RecordingHooks::new()
        .with_launch_facts(Ok(facts))
        .with_line_title(&title)
        .with_presence(s["hooks"]["presence"].as_bool().unwrap())
        .with_persist_bottle_wine_version(s["hooks"]["persistBottleWineVersion"].as_bool().unwrap())
        .with_on_launch({
            let clock = Arc::clone(&rig.clock);
            Arc::new(move || {
                clock.0.fetch_add(session_ms, Ordering::SeqCst);
            })
        })
        .with_tape(tape.clone());
    match answer_of(&s["hooks"]["launch"]) {
        Ok(launched) => {
            hooks = hooks.with_launch(Ok(LaunchHookReply {
                launched: launched.as_bool().unwrap(),
                rotated: false,
            }));
        }
        Err(message) => {
            used.lock()
                .unwrap()
                .insert("hook-error-lines-are-the-managers");
            hooks = hooks.with_launch_rejection(&message);
        }
    }
    if let Err(message) = answer_of(&s["hooks"]["syncSaves"]) {
        used.lock()
            .unwrap()
            .insert("hook-error-lines-are-the-managers");
        hooks = hooks.with_sync_saves(Err(message));
    }
    if let Err(message) = answer_of(&s["hooks"]["updateGOGPlaytime"]) {
        hooks = hooks.with_update_gog_playtime(Err(message));
    }

    // What the Rust channels answer: an unlisted channel rejects by name in the TS, so it does here.
    let rust = &s["rust"];
    let unit = |channel: &str| {
        answers_of(rust, channel)
            .into_iter()
            .next()
            .expect("a channel has an answer")
            .map(|_| ())
    };
    let mut steps = RecordingSteps::new().with_tape(tape.clone());
    steps = steps
        .with_select_script(answers_of(rust, "engine_launch_select"))
        .with_check_wine_script(answers_of(rust, "launch_check_wine_before_launch"))
        .with_recent_add(unit("info_recent_add"))
        .with_end_engine(unit("engine_launch_end"));
    if rust.get("launch_ask_force_uninstall").is_some() {
        let answer = answers_of(rust, "launch_ask_force_uninstall").remove(0);
        steps = steps.with_ask(answer.ok().and_then(|v| v.as_u64()).map(|v| v as usize));
    }
    steps = steps.with_scripts(
        answer_of(&s["scripts"]["before"]).map(|v| v.as_bool().unwrap()),
        answer_of(&s["scripts"]["after"]).map(|v| v.as_bool().unwrap()),
    );
    let shell = RecordingShell::new().with_tape(rig.tape.clone());

    let online_first = s["online"].as_bool().unwrap();
    let ctx = rig.ctx(
        platform,
        online_first,
        Arc::new(RecordingHooks::new()),
        Arc::new(steps),
        Arc::new(shell),
    );
    // The monitor goes offline while `game.getSettings()` is read: the facts read flips it.
    if s["goesOfflineDuringGetSettings"].as_bool() == Some(true) {
        let engine = Arc::clone(&ctx.engine);
        hooks = hooks.with_on_facts(Arc::new(move || {
            engine.online.store(false, Ordering::SeqCst);
        }));
    }
    hooks = adjust(hooks);
    let ctx = ctx.with_hooks(Arc::new(hooks));
    let ctx = match dialogs {
        Some(dialogs) => ctx.with_dialogs(dialogs),
        None => ctx,
    };

    let params = LaunchParams {
        app_name: app_name.clone(),
        runner,
        launch_arguments: s["params"].get("launchArguments").cloned(),
        skip_version_check: s["params"]["skipVersionCheck"].as_bool(),
        args: s["params"].get("args").map(|args| {
            args.as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect()
        }),
    };
    let rt = common::runtime();
    let mut plays = Vec::new();
    let play_count = if s.get("playAgain").is_some() { 2 } else { 1 };
    for n in 1..=play_count {
        if n == 2 {
            // A second Play on the same launcher, after the monitor is set: the flag is never latched. The TS
            // recorder's `tsStore.get` answered the scenario's total again.
            ctx.engine.online.store(
                s["playAgain"]["online"].as_bool().unwrap(),
                Ordering::SeqCst,
            );
            rig.forget_runs_for_me();
            if s["tsStore"]["hasApp"].as_bool().unwrap() {
                rig.reseed_total_played(&app_name, &s["tsStore"]["totalPlayed"]);
            }
        }
        let outcome = rt.block_on(run_launch(&ctx, params.clone(), &FunnelHost::default()));
        settle_store(&rig.host);
        plays.push(match outcome {
            Ok(status) => status.to_value(),
            Err(text) => {
                assert!(
                    text.starts_with("launch:"),
                    "{}: a rejected Play answers a fixed launch word, not {text}",
                    case_id(case)
                );
                json!({ "rejected": text })
            }
        });
    }
    Replay {
        plays,
        events: rig.events(),
    }
}

/// The last event that is neither a bus event nor the engine release is an after `script` event: the launch stopped
/// at its after script. Works on the raw and the filtered list alike.
fn stops_at_after_script(events: &[Value]) -> bool {
    events
        .iter()
        .rev()
        .find(|e| e["kind"] != "bus" && e["channel"] != "engine_launch_end")
        .is_some_and(|e| e["kind"] == "script" && e["when"] == "after")
}

/// The warning an after script that could not be started leaves in `gamelib.log`.
fn after_script_warning(id: &str) -> Value {
    let case = case_named(id);
    let s = &case["scenario"];
    json!({
        "kind": "log",
        "level": "warning",
        "prefix": "Backend",
        "text": format!(
            "The after script of {} ({}) could not be started; finishing the launch without it",
            s["title"].as_str().unwrap(),
            s["appName"].as_str().unwrap()
        ),
    })
}

/// The last event that is not a bus event is the GOG playtime post: the launch stopped at its post. Works on the raw
/// and the filtered list alike.
fn stops_at_gog_post(events: &[Value]) -> bool {
    events
        .iter()
        .rev()
        .find(|e| e["kind"] != "bus")
        .is_some_and(|e| e["kind"] == "hook" && e["hook"] == "updateGOGPlaytime")
}

/// The warning a GOG playtime post that failed leaves in `gamelib.log`; the word is the recording hooks' own.
fn gog_post_warning(title: &str, app_name: &str) -> Value {
    json!({
        "kind": "log",
        "level": "warning",
        "prefix": "Backend",
        "text": format!("Posting playtime session to server failed for {title} ({app_name}): failed"),
    })
}

/// The golden's events with what the deltas drop or reshape taken out; each delta applied is noted in `used`.
fn expected_events(id: &str, used: &Used) -> Vec<Value> {
    let note = |delta: &'static str| {
        used.lock().unwrap().insert(delta);
    };
    let events = read_json(&golden_dir().join("expected").join(id).join("events.json"));
    // What the rig seeds as the stored total and what the session adds, in minutes: the recorded `totalPlayed` is the
    // TS floor of their sum, and Rust rounds it (quick 261128-dtc).
    let scenario = &case_named(id)["scenario"];
    let stored_total = if scenario["tsStore"]["hasApp"].as_bool().unwrap_or(false) {
        scenario["tsStore"]["totalPlayed"].as_f64().unwrap_or(0.0)
    } else {
        0.0
    };
    let session_minutes = scenario["sessionMs"].as_f64().unwrap_or(0.0) / 60_000.0;
    let mut events: Vec<Value> = events
        .as_array()
        .expect("events.json is a list")
        .iter()
        .filter_map(|event| {
            let kind = event["kind"].as_str().unwrap_or_default();
            let member = event["member"].as_str().unwrap_or_default();
            if kind == "bus" {
                note("events-bus-emit");
                return None;
            }
            if matches!(kind, "play" | "config" | "gameConfig") && member != "setSetting"
                || (kind == "hook" && event["hook"] == "getSettings")
            {
                note("reads-folded-into-launch-facts");
                return None;
            }
            let mut event = event.clone();
            if kind == "tsStore"
                && event["key"]
                    .as_str()
                    .is_some_and(|key| key.ends_with(".totalPlayed"))
            {
                let floored = (stored_total + session_minutes).floor();
                assert_eq!(
                    event["value"].as_i64(),
                    Some(floored as i64),
                    "{id}: the recorded total is the TS floor of the stored total plus the session"
                );
                let rounded = (stored_total + session_minutes).round();
                if rounded != floored {
                    note("total-played-rounds-to-the-nearest-minute");
                    event["value"] = json!(rounded as i64);
                }
            }
            if kind == "log" {
                if let Some(parts) = event["text"].as_array() {
                    note("recent-game-warning-text");
                    let joined: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
                    event["text"] = json!(joined.join(" ").replace("Error: ", ""));
                }
                if let Some(text) = event["text"].as_str() {
                    if let Some((head, _)) = text.split_once(" could not release its launch: ") {
                        note("release-warning-is-a-fixed-word");
                        event["text"] =
                            json!(format!("{head} could not release its launch: rejected"));
                    }
                }
                if let Some(prefix) = event["prefix"].get("prefix").cloned() {
                    note("warning-prefix-is-an-options-object");
                    event["prefix"] = prefix;
                }
            }
            Some(event)
        })
        .collect();
    // A Wine check that rejected ended the TS launch there, with nothing released; Rust ends it like a failed
    // engine step (quick 261128-dt7). No log line claimed the rotation before the check in such a case.
    if let Some(app_name) = events
        .last()
        .filter(|e| {
            e["channel"] == "launch_check_wine_before_launch" && e.get("rejected").is_some()
        })
        .map(|e| e["args"][0]["appName"].clone())
    {
        note("wine-check-failure-ends-like-an-engine-step-failure");
        for mut event in release_tail(true) {
            // The tail is the engine-throws golden's: it names that game, this launch's is `app_name`.
            if event["kind"] == "frontend" {
                event["args"][0]["appName"] = app_name.clone();
            } else if event["kind"] == "gameLog" {
                event["target"]["appName"] = app_name.clone();
            }
            events.push(event);
        }
    }
    // A before script that could not be started ended the TS launch after the engine release with nothing else
    // released; Rust ends it like a failed engine step (quick 261128-dt8), after that release. Every golden whose
    // before script runs has a later `launching`, so the stopped one is the one whose last event other than the
    // engine release is its before `script` event. Both games are `alpha`, so the tail needs no renaming.
    let stopped_at_before_script = events
        .iter()
        .rev()
        .find(|e| e["channel"] != "engine_launch_end")
        .is_some_and(|e| e["kind"] == "script" && e["when"] == "before");
    if stopped_at_before_script {
        note("before-script-failure-ends-the-launch");
        let rotated = events
            .iter()
            .any(|e| e["kind"] == "gameLog" && e["rotate"] == json!(true));
        events.extend(release_tail(!rotated));
    }
    // An after script that could not be started skipped the log's end and the whole tail in the TS; Rust logs it and
    // runs the tail (quick 261128-dt9). The tail is the one of the recorded case with the same scenario, read through
    // this function so a later delta reaches it too.
    if stops_at_after_script(&events) {
        note("after-script-failure-runs-the-tail");
        let at = events
            .iter()
            .position(|e| e["kind"] == "script" && e["when"] == "after")
            .expect("the golden has its after script");
        let released = events.split_off(at + 1);
        let sibling = expected_events(FULL_TAIL_CASE, used);
        let end = sibling
            .iter()
            .position(|e| e["kind"] == "gameLog" && e["raw"] == END_OF_LOG)
            .unwrap_or_else(|| panic!("{FULL_TAIL_CASE} has no End of log event"));
        let rotated = events
            .iter()
            .any(|e| e["kind"] == "gameLog" && e["rotate"] == json!(true));
        let mut end_of_log = sibling[end].clone();
        end_of_log["rotate"] = json!(!rotated);
        events.push(after_script_warning(id));
        events.push(end_of_log);
        events.extend(released);
        events.extend(sibling[end + 1..].iter().cloned());
    }
    // A GOG playtime post that failed rejected the TS launch there, with the recent-game write, the upload and `done`
    // skipped; Rust logs it and runs them (quick 261128-dta). The tail is the one of the recorded case whose scenario
    // differs only in the post's answer, read through this function so a later delta reaches it too.
    if stops_at_gog_post(&events) {
        note("gog-playtime-failure-runs-the-tail");
        let case = case_named(id);
        let s = &case["scenario"];
        let sibling = expected_events(GOG_POSTED_CASE, used);
        let post = sibling
            .iter()
            .position(|e| e["kind"] == "hook" && e["hook"] == "updateGOGPlaytime")
            .unwrap_or_else(|| panic!("{GOG_POSTED_CASE} has no updateGOGPlaytime event"));
        events.push(gog_post_warning(
            s["title"].as_str().unwrap(),
            s["appName"].as_str().unwrap(),
        ));
        events.extend(sibling[post + 1..].iter().cloned());
    }
    // The TS sent `done` right before the save upload's `syncing-saves`; Rust announces the upload with
    // `syncing-saves` alone (quick 261128-dtb). This pass is last so that it also sees tails borrowed from a sibling
    // case, and it is idempotent: a list borrowed through this function has already had it.
    let mut kept: Vec<Value> = Vec::with_capacity(events.len());
    for (at, event) in events.iter().enumerate() {
        if is_status(event, "done")
            && events
                .get(at + 1)
                .is_some_and(|next| is_status(next, "syncing-saves"))
        {
            note("save-upload-sends-no-first-done");
            continue;
        }
        kept.push(event.clone());
    }
    kept
}

/// Whether `event` is the frontend's `gameStatusUpdate` with this `status`.
fn is_status(event: &Value, status: &str) -> bool {
    event["kind"] == "frontend"
        && event["channel"] == "gameStatusUpdate"
        && event["args"][0]["status"] == status
}

/// The golden's result with a rejected Play's message taken out (`rejection-text-is-a-fixed-word`).
fn expected_plays(id: &str, used: &Used) -> Vec<Value> {
    // A launch the TS stopped at its after script answers as the game ended in Rust (quick 261128-dt9).
    let recorded = read_json(&golden_dir().join("expected").join(id).join("events.json"));
    if stops_at_after_script(recorded.as_array().expect("events.json is a list")) {
        used.lock()
            .unwrap()
            .insert("after-script-failure-runs-the-tail");
        return expected_plays(FULL_TAIL_CASE, used);
    }
    // A launch the TS stopped at its GOG playtime post answers as the game ended in Rust (quick 261128-dta).
    if stops_at_gog_post(recorded.as_array().expect("events.json is a list")) {
        used.lock()
            .unwrap()
            .insert("gog-playtime-failure-runs-the-tail");
        return expected_plays(GOG_POSTED_CASE, used);
    }
    let result = read_json(&golden_dir().join("expected").join(id).join("result.json"));
    result["plays"]
        .as_array()
        .expect("result.json lists the plays")
        .iter()
        .map(|play| {
            if play.get("rejected").is_some() {
                used.lock()
                    .unwrap()
                    .insert("rejection-text-is-a-fixed-word");
                json!({ "rejected": "<a launch word>" })
            } else {
                play.clone()
            }
        })
        .collect()
}

/// What the Rust Plays answered, with a rejection's fixed word taken out the same way.
fn got_plays(plays: &[Value]) -> Vec<Value> {
    plays
        .iter()
        .map(|play| {
            if play.get("rejected").is_some() {
                json!({ "rejected": "<a launch word>" })
            } else {
                play.clone()
            }
        })
        .collect()
}

fn pretty(events: &[Value]) -> String {
    events
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first place two event lists differ, with the events either side of it (a whole transcript is too long to
/// read in a failure).
fn first_difference(got: &[Value], want: &[Value]) -> Option<String> {
    let at = (0..got.len().max(want.len())).find(|&i| got.get(i) != want.get(i))?;
    let line = |events: &[Value], i: usize| {
        events.get(i).map_or_else(
            || "<none>".to_string(),
            |e| serde_json::to_string(e).unwrap(),
        )
    };
    let before = at.saturating_sub(2);
    Some(format!(
        "event {at} differs\n  after: {}\n  got:  {}\n  want: {}",
        (before..at)
            .map(|i| line(want, i))
            .collect::<Vec<_>>()
            .join("\n         "),
        line(got, at),
        line(want, at)
    ))
}

/// Replays one case and compares it, events and results.
fn compare(case: &Value, used: &Used) {
    let id = case_id(case);
    let got = replay(case, used);
    let want = expected_events(&id, used);
    if let Some(difference) = first_difference(&got.events, &want) {
        panic!("{id}: {difference}");
    }
    assert_eq!(
        got_plays(&got.plays),
        expected_plays(&id, used),
        "{id}: plays"
    );
}

fn deltas() -> serde_json::Map<String, Value> {
    read_json(&golden_dir().join("deltas.json"))
        .as_object()
        .cloned()
        .expect("deltas.json is an object")
}

#[test]
fn the_tracer_replays_in_the_ts_order() {
    let all = cases();
    let tracer = all
        .iter()
        .find(|c| case_id(c) == TRACER)
        .expect("the tracer is a case of cases.json");
    let used: Used = Arc::default();
    let got = replay(tracer, &used);
    let want = expected_events(TRACER, &used);
    assert_eq!(
        got.events,
        want,
        "{TRACER}\n--- got\n{}\n--- want\n{}",
        pretty(&got.events),
        pretty(&want)
    );
    let result = read_json(
        &golden_dir()
            .join("expected")
            .join(TRACER)
            .join("result.json"),
    );
    assert_eq!(json!({ "plays": got.plays }), result);

    // The one per-game log entry of the tracer claims the rotation, as the golden's does.
    let game_logs: Vec<&Value> = got
        .events
        .iter()
        .filter(|e| e["kind"] == "gameLog")
        .collect();
    assert_eq!(game_logs.len(), 1);
    assert_eq!(game_logs[0]["rotate"], json!(true));
}

#[test]
fn the_cross_branch_case_runs_the_after_script_before_the_engine_release() {
    // A Windows game under an engine overlay with both scripts and saves on: the scripts, the overlay, the
    // release and the saves sync all in the TS order.
    let all = cases();
    let case = all
        .iter()
        .find(|c| case_id(c) == "funnel--pairwise-17")
        .expect("pairwise-17 is a case of cases.json");
    let used: Used = Arc::default();
    let got = replay(case, &used).events;
    let at = |kind: &str, key: &str, value: &str| {
        got.iter()
            .position(|e| e["kind"] == kind && e[key] == value)
            .unwrap_or_else(|| panic!("no {kind} event with {key} = {value}"))
    };
    let after_script = at("script", "when", "after");
    let engine_release = at("rust", "channel", "engine_launch_end");
    assert!(
        after_script < engine_release,
        "the after script comes before the engine release"
    );
    assert!(at("script", "when", "before") < at("hook", "hook", "launch"));
}

#[test]
fn golden_funnel_compared_at_its_floor() {
    let all = cases();
    let used: Used = Arc::default();
    let mut compared = 0;
    for case in &all {
        compare(case, &used);
        compared += 1;
    }
    println!("golden funnel: compared {compared} floor {FUNNEL_FLOOR}");
    assert_eq!(
        compared, FUNNEL_FLOOR,
        "golden funnel: the replay compared {compared} cases, the floor is {FUNNEL_FLOOR}"
    );
    assert_eq!(
        compared,
        read_json(&golden_dir().join("MANIFEST.json"))["count"]
            .as_u64()
            .unwrap() as usize,
        "every case of the manifest is replayed"
    );

    // Every delta the replay applied is documented, and every documented delta was used by a case.
    let documented: BTreeSet<String> = deltas().keys().cloned().collect();
    let applied: BTreeSet<String> = lock(&used).iter().map(|d| d.to_string()).collect();
    assert_eq!(applied, documented, "applied deltas against deltas.json");
}

#[test]
fn the_cases_are_exactly_the_manifest() {
    let ids: BTreeSet<String> = cases().iter().map(case_id).collect();
    assert_eq!(ids.len(), cases().len(), "a case id is listed twice");
    assert_eq!(ids.len(), FUNNEL_FLOOR);
    assert!(ids.contains(TRACER));
    for id in &ids {
        assert!(
            golden_dir().join("expected").join(id).is_dir(),
            "{id} has no expected folder"
        );
    }
}

#[test]
fn every_delta_has_a_reason_of_its_own() {
    for (name, reason) in deltas() {
        assert!(
            reason.as_str().is_some_and(|reason| reason.len() > 20),
            "deltas.json documents {name}"
        );
    }
}

fn case_named(id: &str) -> Value {
    cases()
        .into_iter()
        .find(|c| case_id(c) == id)
        .unwrap_or_else(|| panic!("{id} is not a case of cases.json"))
}

/// The four events a launch that ends before the game starts writes after its last step: the engine-throws golden's
/// own, with the per-game log's rotation as the case left it (`rotate` is true only when no line claimed it).
fn release_tail(rotate: bool) -> Vec<Value> {
    let id = "funnel--engine-throws-releases-the-blocker-and-rethrows";
    let events = expected_events(id, &Arc::default());
    let cut = events
        .iter()
        .position(|e| e["channel"] == "engine_launch_select")
        .expect("the golden has its engine step");
    let mut tail = events[cut + 1..].to_vec();
    assert_eq!(tail.len(), 4, "the release tail is four events: {tail:?}");
    assert_eq!(tail[3]["kind"], "gameLog");
    tail[3]["rotate"] = json!(rotate);
    tail
}

/// A replayed failure: everything before the failing event is the golden's, then the release tail, then nothing.
fn assert_ends_like_a_failed_engine_step(
    base: &str,
    got: &Replay,
    is_failing_event: impl Fn(&Value) -> bool,
    rotate: bool,
    text: &str,
) {
    let want = expected_events(base, &Arc::default());
    let cut = got
        .events
        .iter()
        .position(is_failing_event)
        .unwrap_or_else(|| {
            panic!(
                "no failing event in
{}",
                pretty(&got.events)
            )
        });
    assert_eq!(
        got.events[..cut],
        want[..cut],
        "the pre-launch work of {base}"
    );
    assert_eq!(
        got.events[cut + 1..],
        release_tail(rotate),
        "after the failing event of {base}
--- got
{}",
        pretty(&got.events)
    );
    assert_eq!(got.plays, vec![json!({ "rejected": text })]);
}

#[test]
fn a_rejected_before_script_ends_like_a_failed_engine_step() {
    let id = "funnel--before-script-rejects-releases-engine";
    let got = replay(&case_named(id), &Arc::default());
    let cut = got
        .events
        .iter()
        .position(|e| e["channel"] == "engine_launch_end")
        .unwrap_or_else(|| {
            panic!(
                "no engine release in
{}",
                pretty(&got.events)
            )
        });
    let script = got
        .events
        .iter()
        .position(|e| e["kind"] == "script" && e["when"] == "before")
        .expect("the before script ran");
    assert!(script < cut, "the engine release follows the before script");
    let want = expected_events(id, &Arc::default());
    assert_eq!(
        got.events[..=cut],
        want[..=cut],
        "the recorded prefix of {id}"
    );
    assert_eq!(
        got.events[cut + 1..],
        release_tail(false),
        "after the engine release of {id}
--- got
{}",
        pretty(&got.events)
    );
    assert_eq!(
        got.plays,
        vec![json!({ "rejected": "launch:script:before-failed" })]
    );
}

#[test]
fn a_missing_before_script_asks_one_dialog_naming_the_path_and_ends_like_a_failed_engine_step() {
    let id = "funnel--before-script-rejects-releases-engine";
    let mut case = case_named(id);
    case["scenario"]["scripts"]["before"] = json!({ "rejects": SCRIPT_MISSING });
    let dialogs = Arc::new(ScriptedDialogs::new(vec![Some(0)]));
    let got = replay_asking(&case, &Arc::default(), |hooks| hooks, Some(dialogs.clone()));

    // The events are those of any rejected before script: the release, then the tail.
    let cut = got
        .events
        .iter()
        .position(|e| e["channel"] == "engine_launch_end")
        .unwrap_or_else(|| panic!("no engine release in\n{}", pretty(&got.events)));
    let want = expected_events(id, &Arc::default());
    assert_eq!(
        got.events[..=cut],
        want[..=cut],
        "the recorded prefix of {id}"
    );
    assert_eq!(got.events[cut + 1..], release_tail(false));
    assert_eq!(
        got.plays,
        vec![json!({ "rejected": "launch:script:before-failed" })]
    );

    let asked = dialogs.asked();
    assert_eq!(asked.len(), 1, "exactly one dialog: {asked:?}");
    let title = case["scenario"]["title"].as_str().unwrap();
    assert!(
        asked[0].message.contains(title),
        "names the game: {asked:?}"
    );
    assert!(
        asked[0].message.contains("Before launch"),
        "says where to fix it: {asked:?}"
    );
    assert_eq!(asked[0].buttons, vec!["OK".to_string()]);
}

#[test]
fn a_before_script_that_fails_for_another_reason_asks_nothing() {
    let id = "funnel--before-script-rejects-releases-engine";
    let dialogs = Arc::new(ScriptedDialogs::new(vec![]));
    let got = replay_asking(
        &case_named(id),
        &Arc::default(),
        |hooks| hooks,
        Some(dialogs.clone()),
    );
    assert_eq!(
        got.plays,
        vec![json!({ "rejected": "launch:script:before-failed" })]
    );
    assert!(dialogs.asked().is_empty(), "{:?}", dialogs.asked());
}

#[test]
fn an_after_script_stopped_by_the_quit_asks_nothing() {
    let mut case = case_named("funnel--after-script-rejects");
    case["scenario"]["scripts"]["after"] = json!({ "rejects": SCRIPT_STOPPED });
    let dialogs = Arc::new(ScriptedDialogs::new(vec![]));
    replay_asking(&case, &Arc::default(), |hooks| hooks, Some(dialogs.clone()));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(dialogs.asked().is_empty(), "{:?}", dialogs.asked());
}

#[test]
fn an_after_script_that_cannot_start_asks_one_dialog_and_the_tail_runs() {
    for word in [SCRIPT_MISSING, "No such file or directory (os error 2)"] {
        after_script_failure_is_told(word);
    }
}

fn after_script_failure_is_told(word: &str) {
    let id = "funnel--after-script-rejects";
    let mut case = case_named(id);
    case["scenario"]["scripts"]["after"] = json!({ "rejects": word });
    let dialogs = Arc::new(ScriptedDialogs::new(vec![]));
    let got = replay_asking(&case, &Arc::default(), |hooks| hooks, Some(dialogs.clone()));
    // The dialog is asked from a task of its own.
    for _ in 0..200 {
        if !dialogs.asked().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let asked = dialogs.asked();
    assert_eq!(asked.len(), 1, "exactly one dialog: {asked:?}");
    assert!(asked[0].message.contains("Alpha"), "{asked:?}");
    assert!(asked[0].message.contains("After exit"), "{asked:?}");
    let s = got
        .events
        .iter()
        .position(|e| e["kind"] == "script" && e["when"] == "after")
        .unwrap_or_else(|| panic!("no after script in\n{}", pretty(&got.events)));
    assert_eq!(
        got.events[s + 1]["text"],
        "The after script of Alpha (alpha) could not be started; finishing the launch without it"
    );
    assert_eq!(got.events[s + 3]["channel"], "engine_launch_end");
}

#[test]
fn a_wine_check_that_fails_to_answer_ends_like_a_failed_engine_step() {
    let base = "funnel--engine-skip-wine-check-runs";
    let mut case = case_named(base);
    case["scenario"]["rust"]["launch_check_wine_before_launch"] =
        json!({ "rejects": "launch_check_wine_before_launch is down" });
    let got = replay(&case, &Arc::default());
    assert_ends_like_a_failed_engine_step(
        base,
        &got,
        |e| e["channel"] == "launch_check_wine_before_launch",
        true,
        "launch:wine-check:rejected",
    );
}

#[test]
fn a_wine_settings_write_that_fails_ends_like_a_failed_engine_step() {
    let base = "funnel--wine-check-heals-and-persists";
    let got = replay_with(&case_named(base), &Arc::default(), |hooks| {
        hooks.with_wine_settings_write(Err(HookError("rejected")))
    });
    assert_ends_like_a_failed_engine_step(
        base,
        &got,
        |e| e["kind"] == "gameConfig" && e["member"] == "setSetting",
        false,
        "launch:wine-settings-write:rejected",
    );
}

#[test]
fn a_bottle_wine_persist_that_fails_ends_like_a_failed_engine_step() {
    let base = "funnel--persist-bottle-wine-version-hook";
    let got = replay_with(&case_named(base), &Arc::default(), |hooks| {
        hooks.with_persist_bottle_wine_version_reply(Err(HookError("rejected")))
    });
    assert_ends_like_a_failed_engine_step(
        base,
        &got,
        |e| e["kind"] == "hook" && e["hook"] == "persistBottleWineVersion",
        false,
        "launch:persist-bottle-wine:rejected",
    );
}

#[test]
fn a_rejected_after_script_is_logged_and_the_tail_runs() {
    let id = "funnel--after-script-rejects";
    let case = case_named(id);
    let sibling = case_named(FULL_TAIL_CASE);
    // The tail is borrowed from the sibling, so every fact the tail reads has to match.
    for (a, b, what) in [
        (
            &case["scenario"]["runner"],
            &sibling["scenario"]["runner"],
            "runner",
        ),
        (
            &case["scenario"]["appName"],
            &sibling["scenario"]["appName"],
            "appName",
        ),
        (
            &case["scenario"]["title"],
            &sibling["scenario"]["title"],
            "title",
        ),
        (
            &case["scenario"]["native"],
            &sibling["scenario"]["native"],
            "native",
        ),
        (
            &case["scenario"]["platform"],
            &sibling["scenario"]["platform"],
            "platform",
        ),
        (
            &case["scenario"]["isCLINoGui"],
            &sibling["scenario"]["isCLINoGui"],
            "isCLINoGui",
        ),
        (
            &case["scenario"]["online"],
            &sibling["scenario"]["online"],
            "online",
        ),
        (
            &case["scenario"]["tsStore"],
            &sibling["scenario"]["tsStore"],
            "tsStore",
        ),
        (
            &case["scenario"]["globalSettings"],
            &sibling["scenario"]["globalSettings"],
            "globalSettings",
        ),
        (
            &case["scenario"]["gameSettings"]["autoSyncSaves"],
            &sibling["scenario"]["gameSettings"]["autoSyncSaves"],
            "gameSettings.autoSyncSaves",
        ),
        (
            &case["scenario"]["hooks"]["presence"],
            &sibling["scenario"]["hooks"]["presence"],
            "hooks.presence",
        ),
        (
            &case["scenario"]["hooks"]["launch"],
            &sibling["scenario"]["hooks"]["launch"],
            "hooks.launch",
        ),
        (
            &case["scenario"]["sessionMs"],
            &sibling["scenario"]["sessionMs"],
            "sessionMs",
        ),
        (
            &case["scenario"]["rust"]["info_recent_add"],
            &sibling["scenario"]["rust"]["info_recent_add"],
            "rust.info_recent_add",
        ),
        (
            &case["scenario"]["installPath"],
            &sibling["scenario"]["installPath"],
            "installPath",
        ),
        (
            &case["scenario"]["installPlatform"],
            &sibling["scenario"]["installPlatform"],
            "installPlatform",
        ),
    ] {
        assert_eq!(a, b, "{id} and {FULL_TAIL_CASE} differ in {what}");
    }

    let used: Used = Arc::default();
    let got = replay(&case, &used);
    let s = got
        .events
        .iter()
        .position(|e| e["kind"] == "script" && e["when"] == "after")
        .unwrap_or_else(|| panic!("no after script in\n{}", pretty(&got.events)));
    let want = expected_events(id, &used);
    assert_eq!(got.events[..=s], want[..=s], "the recorded prefix of {id}");
    assert_eq!(
        got.events[s + 1],
        json!({
            "kind": "log",
            "level": "warning",
            "prefix": "Backend",
            "text": "The after script of Alpha (alpha) could not be started; finishing the launch without it",
        }),
        "the warning, in\n{}",
        pretty(&got.events)
    );
    assert_eq!(got.events[s + 2]["kind"], "gameLog");
    assert_eq!(got.events[s + 2]["raw"], END_OF_LOG);
    assert_eq!(got.events[s + 2]["rotate"], json!(false));
    assert_eq!(got.events[s + 3]["channel"], "engine_launch_end");
    assert_eq!(
        got.events[s + 3]["args"],
        json!([{ "key": "legendary:alpha" }])
    );

    let sibling_events = expected_events(FULL_TAIL_CASE, &used);
    let end = sibling_events
        .iter()
        .position(|e| e["kind"] == "gameLog" && e["raw"] == END_OF_LOG)
        .expect("the sibling closes its log");
    let tail = &got.events[s + 4..];
    assert_eq!(
        tail,
        &sibling_events[end + 1..],
        "the tail of {FULL_TAIL_CASE}\n--- got\n{}",
        pretty(&got.events)
    );
    assert!(tail
        .iter()
        .any(|e| e["kind"] == "appState" && e["member"] == "wakeLock.stop"));
    let last = tail.last().expect("the tail has events");
    assert_eq!(last["kind"], "frontend");
    assert_eq!(last["args"][0]["status"], "done");

    // The Play answers as the game ended, not as a rejection.
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

#[test]
fn a_rejected_gog_playtime_post_is_logged_and_the_tail_runs() {
    let id = "funnel--gog-playtime-post-rejects";
    let case = case_named(id);
    let sibling = case_named(GOG_POSTED_CASE);
    // The tail is borrowed from the sibling, so the scenarios differ only in the post's answer.
    let without_post = |case: &Value| {
        let mut scenario = case["scenario"].clone();
        scenario["hooks"]
            .as_object_mut()
            .expect("hooks is an object")
            .remove("updateGOGPlaytime");
        scenario
    };
    assert_eq!(
        without_post(&case),
        without_post(&sibling),
        "{id} and {GOG_POSTED_CASE} differ in more than the post's answer"
    );
    assert!(case["scenario"]["hooks"]["updateGOGPlaytime"]
        .get("rejects")
        .is_some());
    assert!(sibling["scenario"]["hooks"]["updateGOGPlaytime"]
        .get("rejects")
        .is_none());

    let used: Used = Arc::default();
    let got = replay(&case, &used);
    let post = |events: &[Value]| {
        events
            .iter()
            .position(|e| e["kind"] == "hook" && e["hook"] == "updateGOGPlaytime")
            .unwrap_or_else(|| panic!("no GOG playtime post in\n{}", pretty(events)))
    };
    let p = post(&got.events);
    let want = expected_events(id, &used);
    assert_eq!(got.events[..=p], want[..=p], "the recorded prefix of {id}");
    assert_eq!(
        got.events[p + 1],
        gog_post_warning("Alpha", "gog-app"),
        "the warning, in\n{}",
        pretty(&got.events)
    );
    assert_eq!(
        got.events[p + 1]["text"],
        "Posting playtime session to server failed for Alpha (gog-app): failed"
    );

    let sibling_events = expected_events(GOG_POSTED_CASE, &used);
    let tail = &got.events[p + 2..];
    assert_eq!(
        tail,
        &sibling_events[post(&sibling_events) + 1..],
        "the tail of {GOG_POSTED_CASE}\n--- got\n{}",
        pretty(&got.events)
    );
    assert!(tail
        .iter()
        .any(|e| e["kind"] == "rust" && e["channel"] == "info_recent_add"));
    let last = tail.last().expect("the tail has events");
    assert_eq!(last["kind"], "frontend");
    assert_eq!(last["args"][0]["status"], "done");

    // The Play answers as the game ended, not as a rejection.
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

#[test]
fn a_rejected_gog_playtime_post_still_uploads_the_saves() {
    let base = "funnel--pairwise-05";
    let mut case = case_named(base);
    let s = &case["scenario"];
    assert_eq!(s["runner"], "gog", "{base} is a GOG launch");
    assert_eq!(s["online"], json!(true), "{base} is online");
    assert_eq!(
        s["gameSettings"]["autoSyncSaves"],
        json!(true),
        "{base} syncs saves"
    );
    assert_eq!(
        s["globalSettings"]["disablePlaytimeSync"],
        json!(true),
        "{base} skips the post"
    );
    assert_eq!(
        s["hooks"]["launch"]["resolves"],
        json!(true),
        "{base} launches"
    );
    assert!(
        s["hooks"]["syncSaves"].get("rejects").is_none(),
        "{base}: syncSaves rejects"
    );
    assert_ne!(
        s["goesOfflineDuringGetSettings"],
        json!(true),
        "{base} goes offline"
    );

    case["scenario"]["globalSettings"]["disablePlaytimeSync"] = json!(false);
    case["scenario"]["hooks"]["updateGOGPlaytime"] = json!({ "rejects": "gog is unreachable" });
    let used: Used = Arc::default();
    let want = expected_events(base, &used);
    let w = want
        .iter()
        .position(|e| {
            e["kind"] == "log"
                && e["text"]
                    == "Posting playtime session to server skipped - playtime sync disabled"
        })
        .expect("the recorded launch skips the post");
    let got = replay(&case, &used);
    assert_eq!(got.events[..w], want[..w], "the recorded prefix of {base}");
    assert!(
        got.events[w]["kind"] == "hook"
            && got.events[w]["hook"] == "updateGOGPlaytime"
            && got.events[w]["runner"] == "gog",
        "the post, in\n{}",
        pretty(&got.events)
    );
    assert_eq!(
        got.events[w + 1],
        gog_post_warning("Title of gog", "gog-app"),
        "the warning, in\n{}",
        pretty(&got.events)
    );
    let tail = &got.events[w + 2..];
    assert_eq!(
        tail,
        &want[w + 1..],
        "the tail of {base}\n--- got\n{}",
        pretty(&got.events)
    );
    assert!(tail
        .iter()
        .any(|e| e["kind"] == "hook" && e["hook"] == "syncSaves"));
    assert!(tail
        .iter()
        .any(|e| e["kind"] == "log" && e["text"] == "Saves uploaded for Title of gog"));
    let last = tail.last().expect("the tail has events");
    assert_eq!(last["kind"], "frontend");
    assert_eq!(last["args"][0]["status"], "done");
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

const NO_GUI_CASE: &str = "funnel--cli-no-gui-exits";

/// The app exits the funnel asked for, as the recording shell noted them on the tape.
fn exit_calls(events: &[Value]) -> Vec<usize> {
    events
        .iter()
        .enumerate()
        .filter(|(_, e)| e["kind"] == "appState" && e["member"] == "exit")
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn no_gui_launch_whose_game_did_not_run_asks_for_no_exit() {
    // 98.5-28: the link rule owns the exit after a launch that left no game session, once the failure box is gone; the
    // funnel's own exit would close GameLib under it. The recorded case, with only the launch hook's answer changed.
    let mut case = case_named(NO_GUI_CASE);
    assert_eq!(case["scenario"]["isCLINoGui"], json!(true));
    case["scenario"]["hooks"]["launch"] = json!({ "resolves": false });
    let got = replay(&case, &Arc::default());
    assert_eq!(
        exit_calls(&got.events),
        Vec::<usize>::new(),
        "{}",
        pretty(&got.events)
    );
    // `done` is still the launch's last status, and the Play answers `error`.
    let last_status = got
        .events
        .iter()
        .rev()
        .find(|e| e["kind"] == "frontend")
        .expect("the launch sent a status");
    assert_eq!(
        last_status["args"][0]["status"],
        "done",
        "{}",
        pretty(&got.events)
    );
    assert_eq!(got.plays, vec![json!({ "status": "error" })]);
}

#[test]
fn no_gui_launch_whose_game_ran_exits_once_after_done() {
    // The recorded case, unchanged: the golden's own exit stays.
    let case = case_named(NO_GUI_CASE);
    let got = replay(&case, &Arc::default());
    let exits = exit_calls(&got.events);
    assert_eq!(exits.len(), 1, "{}", pretty(&got.events));
    let done = got
        .events
        .iter()
        .rposition(|e| e["kind"] == "frontend" && e["args"][0]["status"] == "done")
        .expect("the launch sent done");
    assert!(
        done < exits[0],
        "the exit comes after done in\n{}",
        pretty(&got.events)
    );
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

#[test]
fn a_cloud_saves_upload_sends_syncing_saves_without_a_done_first() {
    let id = "funnel--saves-download-rejects-logs-and-goes-on";
    let case = case_named(id);
    let s = &case["scenario"];
    assert_eq!(
        s["gameSettings"]["autoSyncSaves"],
        json!(true),
        "{id}: gameSettings.autoSyncSaves"
    );
    assert_eq!(s["online"], json!(true), "{id}: online");
    assert_eq!(
        s["hooks"]["launch"]["resolves"],
        json!(true),
        "{id}: hooks.launch.resolves"
    );

    let statuses = |events: &[Value]| -> Vec<String> {
        events
            .iter()
            .filter(|e| e["kind"] == "frontend" && e["channel"] == "gameStatusUpdate")
            .map(|e| e["args"][0]["status"].as_str().unwrap().to_string())
            .collect()
    };
    let used: Used = Arc::default();
    let got = replay(&case, &used);
    assert_eq!(
        statuses(&got.events),
        [
            "syncing-saves",
            "launching",
            "launching",
            "syncing-saves",
            "done"
        ],
        "in\n{}",
        pretty(&got.events)
    );
    let recorded = read_json(&golden_dir().join("expected").join(id).join("events.json"));
    assert_eq!(
        statuses(recorded.as_array().expect("events.json is a list")),
        [
            "syncing-saves",
            "launching",
            "launching",
            "done",
            "syncing-saves",
            "done"
        ],
        "the recorded statuses: the delta is exactly the one removal"
    );

    let upload = got
        .events
        .iter()
        .rposition(|e| is_status(e, "syncing-saves"))
        .expect("the upload's syncing-saves");
    assert!(
        got.events[upload - 1]["kind"] == "rust"
            && got.events[upload - 1]["channel"] == "info_recent_add",
        "the event before the upload's syncing-saves, in\n{}",
        pretty(&got.events)
    );
    assert_eq!(
        got.events[upload + 1],
        json!({
            "kind": "log",
            "level": "info",
            "prefix": "Backend",
            "text": "Uploading saves for Alpha",
        }),
        "the log after the upload's syncing-saves"
    );

    assert_eq!(got.events, expected_events(id, &used));
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

/// The scenario of `funnel--pairwise-05` the two launch-hook timing tests give pre-launch work to, asserted so a
/// changed recording cannot quietly change what they prove.
fn timed_pairwise_case() -> Value {
    let base = "funnel--pairwise-05";
    let mut case = case_named(base);
    let s = &case["scenario"];
    assert_eq!(s["runner"], "gog", "{base}: runner");
    assert_eq!(s["online"], json!(true), "{base}: online");
    assert_eq!(
        s["gameSettings"]["autoSyncSaves"],
        json!(true),
        "{base}: gameSettings.autoSyncSaves"
    );
    assert_eq!(
        s["scripts"]["before"]["resolves"],
        json!(true),
        "{base}: scripts.before.resolves"
    );
    assert_eq!(
        s["hooks"]["launch"]["resolves"],
        json!(true),
        "{base}: hooks.launch.resolves"
    );
    assert_eq!(
        s["tsStore"],
        json!({ "hasApp": true, "totalPlayed": 120 }),
        "{base}: tsStore"
    );
    assert_eq!(s["sessionMs"], json!(90_000), "{base}: sessionMs");
    assert_eq!(
        s["globalSettings"]["disablePlaytimeSync"],
        json!(true),
        "{base}: globalSettings.disablePlaytimeSync"
    );
    // 90 s of pre-launch work, as long as the game ran.
    case["scenario"]["preLaunchMs"] =
        json!({ "savesDownload": 20_000, "engineStep": 10_000, "beforeScript": 60_000 });
    case
}

#[test]
fn the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work() {
    let base = "funnel--pairwise-05";
    let case = timed_pairwise_case();
    let used: Used = Arc::default();
    let want = expected_events(base, &used);
    let got = replay(&case, &used);

    // The game ends after 90 s of pre-launch work and 90 s of play: its end is 3 minutes after the Play.
    let mut want_timed = want.clone();
    let last_played = want_timed
        .iter_mut()
        .find(|e| e["kind"] == "tsStore" && e["key"] == "gog-app.lastPlayed")
        .expect("the golden writes lastPlayed");
    assert_eq!(last_played["value"], json!("2026-01-01T00:01:30.000Z"));
    last_played["value"] = json!("2026-01-01T00:03:00.000Z");

    if let Some(difference) = first_difference(&got.events, &want_timed) {
        panic!("{difference}");
    }
    // The reader: the total grows by the session alone, whatever the rounding makes of it.
    let total = |events: &[Value]| {
        events
            .iter()
            .find(|e| e["kind"] == "tsStore" && e["key"] == "gog-app.totalPlayed")
            .map(|e| e["value"].clone())
            .expect("a totalPlayed write")
    };
    assert_eq!(total(&got.events), total(&want));
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

#[test]
fn the_gog_playtime_post_counts_from_the_launch_hook() {
    let mut case = timed_pairwise_case();
    case["scenario"]["globalSettings"]["disablePlaytimeSync"] = json!(false);
    let used: Used = Arc::default();
    let got = replay(&case, &used);

    let posts: Vec<&Value> = got
        .events
        .iter()
        .filter(|e| e["kind"] == "hook" && e["hook"] == "updateGOGPlaytime")
        .collect();
    assert_eq!(posts.len(), 1, "one post, in\n{}", pretty(&got.events));
    assert_eq!(
        posts[0]["args"],
        json!(["2026-01-01T00:01:30.000Z", "2026-01-01T00:03:00.000Z"]),
        "the post counts the 90 s the game ran, in\n{}",
        pretty(&got.events)
    );
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

#[test]
fn the_stored_total_rounds_the_session_to_the_nearest_minute() {
    let base = case_named(TRACER);
    let s = &base["scenario"];
    assert_eq!(
        s["tsStore"]["hasApp"],
        json!(false),
        "{TRACER}: tsStore.hasApp"
    );
    assert_eq!(
        s["hooks"]["launch"]["resolves"],
        json!(true),
        "{TRACER}: hooks.launch.resolves"
    );
    for (session_ms, minutes) in [
        (29_000u64, 0i64),
        (30_000, 1),
        (89_000, 1),
        (90_000, 2),
        (150_000, 3),
    ] {
        let mut case = base.clone();
        case["scenario"]["sessionMs"] = json!(session_ms);
        let used: Used = Arc::default();
        let got = replay(&case, &used);
        let totals: Vec<Value> = got
            .events
            .iter()
            .filter(|e| {
                e["kind"] == "tsStore" && e["op"] == "set" && e["key"] == "alpha.totalPlayed"
            })
            .map(|e| e["value"].clone())
            .collect();
        assert_eq!(
            totals,
            vec![json!(minutes)],
            "a session of {session_ms} ms, in
{}",
            pretty(&got.events)
        );
    }
}

/// The `text` of each per-game log line of a transcript, in order.
fn game_log_texts(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|e| e["kind"] == "gameLog")
        .map(|e| e["text"].clone())
        .collect()
}

#[test]
fn the_game_settings_alone_decide_the_per_game_log_and_its_warnings() {
    // `gameConfigSettings` is the TS recorder's second store. Quick 261128-dtd made the game's settings the only
    // owner of `verboseLogs`, so the second store is set against them here and must decide nothing.
    let mut off = case_named(TRACER);
    off["scenario"]["gameSettings"]["verboseLogs"] = json!(false);
    off["scenario"]["gameConfigSettings"]["verboseLogs"] = json!(true);
    let used: Used = Arc::default();
    let got = replay(&off, &used);
    let warnings = expected_events("funnel--pairwise-04", &used);
    assert_eq!(
        game_log_texts(&got.events),
        game_log_texts(&warnings),
        "settings off, game config on: the two forced warnings and nothing else, in\n{}",
        pretty(&got.events)
    );
    assert!(
        !got.events
            .iter()
            .any(|e| e["kind"] == "gameLog" && e["raw"] == END_OF_LOG),
        "a disabled log has no End of log, in\n{}",
        pretty(&got.events)
    );
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);

    let mut on = case_named(TRACER);
    on["scenario"]["gameSettings"]["verboseLogs"] = json!(true);
    on["scenario"]["gameConfigSettings"]["verboseLogs"] = json!(false);
    let used: Used = Arc::default();
    let got = replay(&on, &used);
    let want = expected_events(TRACER, &used);
    if let Some(difference) = first_difference(&got.events, &want) {
        panic!("settings on, game config off: {difference}");
    }
    assert_eq!(got.plays, vec![json!({ "status": "done" })]);
}

#[test]
fn no_recorded_case_reads_two_different_verbose_logs() {
    for case in cases() {
        let s = &case["scenario"];
        assert_eq!(
            s["gameSettings"]["verboseLogs"],
            s["gameConfigSettings"]["verboseLogs"],
            "{}: a recorded case where the game's settings and the game config disagree on verboseLogs needs a \
             delta, now that the game's settings own the key (quick 261128-dtd)",
            case_id(&case)
        );
    }
}
