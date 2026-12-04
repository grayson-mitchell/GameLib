//! Replays `golden/client_setup` (90-06, recorded from the TypeScript `ensureSteamClientReady` and
//! `startGuidedClientInstall`) against [`ClientSetup`] (90-09).
//!
//! D-21: the case's own platform is injected, so darwin, linux and win32 replay on every CI leg, and nothing
//! executes: the [`SpawnPort`] here records every call and runs none, and the download writes no file. The
//! install probe of darwin and linux is answered by the case and recorded (the host's own
//! `/Applications/Steam.app` never decides a replay), exactly as the oracle answered its `existsSync` spy;
//! every other path, the win32 `steam.exe`, the `libraryfolders.vdf` and an already-downloaded payload, is a
//! real seeded file under a temp directory standing in for `<HOME>`.
//!
//! What a case compares, per step: the reply, the `steamClientSetupRequired` and
//! `steamSetupDownloadProgress` emits, and the outcomes the oracle recorded in order (`existsSync` probe,
//! `downloadFile` `{url, dest}`, `spawnAsync` `[program, argv]`, `openExternal` `[url]`). The recorded
//! `spawnAsync` options (`{windowsHide: true}` on win32) have no counterpart on the port: they are the shell
//! implementation's to honour (90-14), so the third argument is not compared.
//!
//! Two cases are replayed as documented deltas (quick 261203-7fy, `client_setup/deltas.json`): the
//! `already-downloaded` ones. The TypeScript launched any file found at the payload path; the Rust launches
//! only an installer the running process downloaded, so it downloads again first. Those two seed the file as
//! the recording did, but their steps are taken from the recording of the twin case that seeds none
//! ([`DELTA_TWINS`]), never authored by hand.
//!
//! One case is replayed as a second kind of documented delta (quick 261203-qas, the same file):
//! `client_setup--guided-download-fails`. The TypeScript sent its download error frame with percent 0 after
//! running frames that carried a real percent; the Rust keeps the percent of the last running frame there,
//! the state the error frame's bytes already came from. Its expectation is derived from the recording by
//! one rule, [`error_frame_keeps_last_percent`], applied to every case ([`ERROR_PERCENT_DELTAS`] names the
//! cases it changes). No recorded case file is edited.
//!
//! One case is replayed as a third kind of documented delta (quick 261204-vzf, the same file):
//! `client_setup--non-numeric-appid`. The TypeScript answered a non-numeric appId with status
//! `needs-install` and the `Invalid appId` error; the Rust answers `invalid-app-id`, with the same `ready`
//! and the same error, so a reader that branches on status alone cannot take it for a missing client. Its
//! expectation is derived from the recording by [`invalid_app_id_has_its_own_status`], applied to every case
//! ([`INVALID_APP_ID_DELTAS`] names the cases it changes). No recorded case file is edited.
//!
//! The recorded download ticks are the oracle's `[bytes, speed, percent]`. The port reports
//! `(received, total)`, so each case scripts the pair whose computed percent is the recorded one (a negative
//! or NaN percent has no `(u64, Option<u64>)` form; it is a missing or zero total).

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_steamsvc::client_setup::{install_paths, ClientPlatform, ClientSetup};
use gamelib_steamsvc::ports::{HelperExit, PortFuture, SpawnPort};
use serde_json::{json, Value};

/// What the scripted download does: the `(received, total)` ticks, then optionally a failure.
struct DownloadScript {
    ticks: Vec<(u64, Option<u64>)>,
    fails: Option<&'static str>,
}

/// What the scripted launcher answers.
enum SpawnScript {
    Exit(i32),
    Throws(&'static str),
}

struct Script {
    download: DownloadScript,
    spawn: SpawnScript,
    open_fails: Option<&'static str>,
}

/// The oracle's `TICKS` (25, 50, 100 percent of a 4 MiB payload).
fn standard_ticks() -> Vec<(u64, Option<u64>)> {
    vec![
        (1_048_576, Some(4_194_304)),
        (2_097_152, Some(4_194_304)),
        (4_194_304, Some(4_194_304)),
    ]
}

/// The scripts of the oracle's guided cases, by case id.
fn script_for(id: &str) -> Option<Script> {
    let script = |ticks, fails, spawn, open_fails| Script {
        download: DownloadScript { ticks, fails },
        spawn,
        open_fails,
    };
    let ok = SpawnScript::Exit(0);
    Some(match id {
        "client_setup--guided-darwin"
        | "client_setup--guided-win32"
        | "client_setup--guided-darwin-already-downloaded"
        | "client_setup--guided-win32-already-downloaded" => {
            script(standard_ticks(), None, ok, None)
        }
        "client_setup--guided-linux-link-out" => script(vec![], None, ok, None),
        "client_setup--guided-linux-link-out-fails" => {
            script(vec![], None, ok, Some("no handler for https"))
        }
        "client_setup--guided-download-fails" => {
            script(vec![(1_048_576, Some(4_194_304))], Some("boom"), ok, None)
        }
        "client_setup--guided-darwin-download-fails" => {
            script(vec![], Some("Failed to get headers"), ok, None)
        }
        "client_setup--guided-spawn-fails" | "client_setup--guided-darwin-spawn-fails" => {
            script(standard_ticks(), None, SpawnScript::Exit(1), None)
        }
        "client_setup--guided-win32-spawn-throws" => script(
            standard_ticks(),
            None,
            SpawnScript::Throws("spawn powershell ENOENT"),
            None,
        ),
        // 12.66 percent rounds to 13, 140.06 clamps to 100, no total and a zero total are 0.
        "client_setup--guided-win32-progress-clamped" => script(
            vec![
                (1000, Some(7900)),
                (2000, Some(1428)),
                (3000, None),
                (4000, Some(0)),
            ],
            None,
            ok,
            None,
        ),
        _ => return None,
    })
}

/// Cases replayed against a documented difference from the recording (`client_setup/deltas.json`), each
/// with the case that records what the Rust does instead: the same start with no file at the payload path.
const DELTA_TWINS: &[(&str, &str)] = &[
    (
        "client_setup--guided-darwin-already-downloaded",
        "client_setup--guided-darwin",
    ),
    (
        "client_setup--guided-win32-already-downloaded",
        "client_setup--guided-win32",
    ),
];

/// The cases [`error_frame_keeps_last_percent`] changes (quick 261203-qas, `client_setup/deltas.json`).
/// `client_setup--guided-darwin-download-fails` is absent: its only running frame carried 0, so the rule
/// leaves it as recorded.
const ERROR_PERCENT_DELTAS: &[&str] = &["client_setup--guided-download-fails"];

/// Quick 261203-qas. The recorded TypeScript sent a failed download's `steamSetupDownloadProgress` error
/// frame with percent 0, after running frames that carried a real percent; the Rust keeps the percent of
/// the last running frame, as it already kept its bytes. The expectation is derived from the recording by
/// this one rule, never by hand: within a step, the `percent` of an `error` frame becomes the `percent` of
/// the last `running` frame before it in that step. Nothing else moves (the bytes already match).
fn error_frame_keeps_last_percent(case: &Case) -> Case {
    let mut derived = case.clone();
    if let Some(steps) = derived.value["steps"].as_array_mut() {
        for step in steps {
            let Some(emits) = step["emits"].as_array_mut() else {
                continue;
            };
            let mut last_running: Option<Value> = None;
            for emit in emits {
                if emit["channel"] != "steamSetupDownloadProgress" {
                    continue;
                }
                let frame = &mut emit["args"][0];
                match frame["state"].as_str() {
                    Some("running") => last_running = Some(frame["percent"].clone()),
                    Some("error") => {
                        if let Some(percent) = &last_running {
                            frame["percent"] = percent.clone();
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    derived
}

/// The cases [`invalid_app_id_has_its_own_status`] changes (quick 261204-vzf, `client_setup/deltas.json`).
const INVALID_APP_ID_DELTAS: &[&str] = &["client_setup--non-numeric-appid"];

/// Quick 261204-vzf. The recorded TypeScript answered a non-numeric appId with status `needs-install`,
/// `ready` false and the error `Invalid appId: "<id>"`; the Rust answers status `invalid-app-id` with the same
/// `ready` and the same error, and still emits nothing and probes nothing (T-21-05). The expectation is
/// derived from the recording by this one rule, never by hand: within an `ensureSteamClientReady` step, a
/// recorded result whose status is `needs-install` and whose error begins `Invalid appId: ` takes status
/// `invalid-app-id`. Nothing else moves.
fn invalid_app_id_has_its_own_status(case: &Case) -> Case {
    let mut derived = case.clone();
    if let Some(steps) = derived.value["steps"].as_array_mut() {
        for step in steps {
            if step["op"] != "ensureSteamClientReady" {
                continue;
            }
            let result = &mut step["result"];
            let refused_as_missing = result["status"] == "needs-install"
                && result["error"]
                    .as_str()
                    .is_some_and(|e| e.starts_with("Invalid appId: "));
            if refused_as_missing {
                result["status"] = json!("invalid-app-id");
            }
        }
    }
    derived
}

/// The case the replay runs: the case itself, except for a twin delta case, which keeps its own seed and
/// takes the steps of its twin's recording; then, for every case, [`error_frame_keeps_last_percent`] and
/// [`invalid_app_id_has_its_own_status`].
fn replayed_case(case: &Case, all: &[Case]) -> Case {
    let Some((_, twin)) = DELTA_TWINS.iter().find(|(id, _)| *id == case.id) else {
        return invalid_app_id_has_its_own_status(&error_frame_keeps_last_percent(case));
    };
    let twin = all
        .iter()
        .find(|c| c.id == *twin)
        .expect("the recording the delta case borrows its steps from");
    let mut derived = case.clone();
    derived.value["steps"] = twin.value["steps"].clone();
    invalid_app_id_has_its_own_status(&error_frame_keeps_last_percent(&derived))
}

/// A [`SpawnPort`] that records every call and executes none.
struct RecordingSpawn {
    script: Script,
    home: String,
    calls: Mutex<Vec<Value>>,
}

impl RecordingSpawn {
    fn record(&self, call: &str, args: Vec<Value>) {
        self.calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(json!({ "call": call, "args": args }));
    }

    fn drain(&self) -> Vec<Value> {
        std::mem::take(&mut *self.calls.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn spell(&self, text: &str) -> String {
        spell_home(text, &self.home)
    }
}

/// `text` with every backslash a slash and the home spelled `<HOME>`, as the oracle spelled its paths. The
/// home gets the same slash spelling first: a Windows temp dir is `C:\Users\...`, and would otherwise never
/// match the text, whose backslashes are already slashes.
fn spell_home(text: &str, home: &str) -> String {
    text.replace('\\', "/")
        .replace(&home.replace('\\', "/"), "<HOME>")
}

impl SpawnPort for RecordingSpawn {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.record("openExternal", vec![json!(url)]);
        match self.script.open_fails {
            Some(message) => Err(message.to_string()),
            None => Ok(()),
        }
    }

    fn spawn_helper<'a>(
        &'a self,
        program: &'a str,
        argv: &'a [String],
    ) -> PortFuture<'a, Result<HelperExit, String>> {
        let spelled: Vec<String> = argv.iter().map(|a| self.spell(a)).collect();
        self.record("spawnAsync", vec![json!(program), json!(spelled)]);
        let answer = match &self.script.spawn {
            SpawnScript::Exit(code) => Ok(HelperExit { code: Some(*code) }),
            SpawnScript::Throws(message) => Err(message.to_string()),
        };
        Box::pin(async move { answer })
    }

    fn download<'a>(
        &'a self,
        url: &'a str,
        dest: &'a Path,
        progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> PortFuture<'a, Result<(), String>> {
        self.record(
            "downloadFile",
            vec![json!({ "url": url, "dest": self.spell(&dest.to_string_lossy()) })],
        );
        for (received, total) in &self.script.download.ticks {
            progress(*received, *total);
        }
        let answer = match self.script.download.fails {
            Some(message) => Err(message.to_string()),
            None => Ok(()),
        };
        Box::pin(async move { answer })
    }
}

/// Whether the oracle's case answered the darwin and linux install probe true.
fn installed_for(id: &str) -> bool {
    id.starts_with("client_setup--ready-") || id.starts_with("client_setup--needs-launch-")
}

/// The golden outcomes of a step, with a `spawnAsync`'s options dropped (see the module note).
fn recorded_outcomes(step: &Step) -> Vec<Value> {
    step.outcomes()
        .into_iter()
        .map(|mut outcome| {
            if outcome["call"] == "spawnAsync" {
                if let Some(args) = outcome["args"].as_array_mut() {
                    args.truncate(2);
                }
            }
            outcome
        })
        .collect()
}

async fn replay(case: &Case) -> Vec<String> {
    let id = case.id.as_str();
    let mut problems = Vec::new();
    let Some(platform) = ClientPlatform::from_word(case.platform()) else {
        return vec![format!("{id}: a platform the oracle never recorded")];
    };

    let dir = tempfile::Builder::new()
        .prefix("gamelib-steamsvc-client-setup-")
        .tempdir()
        .expect("temp dir standing in for HOME");
    let home = dir.path().to_path_buf();
    let home_text = home.to_string_lossy().into_owned();
    write_seed_files(&home, &case.seed_files());

    let steam_path: Option<String> = case
        .seed_config()
        .and_then(|c| c["defaultSteamPath"].as_str())
        .map(|p| p.replace("<HOME>", &home_text));

    let script = script_for(id).unwrap_or(Script {
        download: DownloadScript {
            ticks: vec![],
            fails: None,
        },
        spawn: SpawnScript::Exit(0),
        open_fails: None,
    });
    let spawn = Arc::new(RecordingSpawn {
        script,
        home: home_text.clone(),
        calls: Mutex::new(Vec::new()),
    });
    let emitter = Arc::new(RecordingEmitter::new());

    // The install probe: the fixed paths of darwin and linux are answered by the case and recorded, every
    // other path is the real (seeded) file system.
    let probe_paths = install_paths(platform, &home);
    let probed: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let installed = installed_for(id);
    let exists = {
        let probed = probed.clone();
        let home_text = home_text.clone();
        Arc::new(move |path: &Path| {
            if probe_paths.iter().any(|p| p == path) {
                probed
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(spell_home(&path.to_string_lossy(), &home_text));
                return installed;
            }
            path.exists()
        })
    };

    let setup = ClientSetup::new(
        platform,
        home.clone(),
        home.join("steam_store"),
        Arc::new(move || steam_path.clone()),
        spawn.clone(),
        emitter.clone(),
    )
    .with_exists_probe(exists);

    let mut emitted_before = 0;
    for (index, step) in case.steps().iter().enumerate() {
        let result = match step.op() {
            "ensureSteamClientReady" => {
                let app_id = step.input()["appId"].as_str().unwrap_or_default();
                setup.ensure_steam_client_ready(app_id).to_wire()
            }
            "startGuidedClientInstall" => setup.start_guided_client_install().await.to_wire(),
            other => {
                problems.push(format!(
                    "{id} step {index}: an op the oracle never recorded: {other}"
                ));
                continue;
            }
        };
        if &result != step.result() {
            problems.push(format!(
                "{id} step {index}: the reply was {result}, the recording says {}",
                step.result()
            ));
        }

        let all_emits = emitter.emits();
        let emits = all_emits[emitted_before..].to_vec();
        emitted_before = all_emits.len();
        if emits != step.emits() {
            problems.push(format!(
                "{id} step {index}: the emits were {emits:?}, the recording says {:?}",
                step.emits()
            ));
        }

        // The probe calls and the port calls, in the order the oracle recorded them: probes first (the
        // readiness steps make no port call, the guided steps make no probe call).
        let mut outcomes: Vec<Value> = std::mem::take(&mut *probed.lock().unwrap())
            .into_iter()
            .map(|path| json!({ "call": "existsSync", "args": [path] }))
            .collect();
        outcomes.extend(spawn.drain());
        let recorded = recorded_outcomes(step);
        if outcomes != recorded {
            problems.push(format!(
                "{id} step {index}: the outcomes were {outcomes:?}, the recording says {recorded:?}"
            ));
        }
    }

    problems
}

#[tokio::test]
async fn client_setup_answers_and_launches_what_the_typescript_did() {
    let (cases, manifest) = load_family("client_setup").expect("golden/client_setup loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "client_setup");
        if case
            .steps()
            .iter()
            .any(|s| s.op() == "startGuidedClientInstall")
            && script_for(&case.id).is_none()
        {
            problems.push(format!("{}: a guided case with no script", case.id));
        }
        problems.extend(replay(&replayed_case(case, &cases)).await);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report(&format!(
        "golden client_setup: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn every_url_a_case_records_is_https_and_only_open_or_powershell_spawn() {
    let (cases, _) = load_family("client_setup").expect("golden/client_setup loads");
    let mut urls = 0;
    for case in &cases {
        for step in case.steps() {
            for outcome in step.outcomes() {
                match outcome["call"].as_str().unwrap_or_default() {
                    "downloadFile" => {
                        urls += 1;
                        assert!(outcome["args"][0]["url"]
                            .as_str()
                            .unwrap_or_default()
                            .starts_with("https://"));
                    }
                    "openExternal" => {
                        urls += 1;
                        assert!(outcome["args"][0]
                            .as_str()
                            .unwrap_or_default()
                            .starts_with("https://"));
                    }
                    "spawnAsync" => {
                        let program = outcome["args"][0].as_str().unwrap_or_default();
                        assert!(["open", "powershell"].contains(&program), "{program}");
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(urls > 0, "the family records at least one URL");
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(GOLDEN_ROOT)
            .join("client_setup")
            .join("deltas.json"),
    )
    .expect("client_setup/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let documented: BTreeSet<&str> = deltas.keys().map(String::as_str).collect();

    let twins: BTreeSet<&str> = DELTA_TWINS.iter().map(|(id, _)| *id).collect();
    let error_percent: BTreeSet<&str> = ERROR_PERCENT_DELTAS.iter().copied().collect();
    let invalid_app_id: BTreeSet<&str> = INVALID_APP_ID_DELTAS.iter().copied().collect();
    assert!(
        twins.is_disjoint(&error_percent)
            && twins.is_disjoint(&invalid_app_id)
            && error_percent.is_disjoint(&invalid_app_id),
        "a case is one kind of delta"
    );
    let treated: BTreeSet<&str> = twins
        .iter()
        .chain(&error_percent)
        .chain(&invalid_app_id)
        .copied()
        .collect();
    assert_eq!(documented, treated, "deltas.json names the replay's deltas");

    // A twin delta is exactly a case that seeds a file under `redist`: the Rust no longer trusts such a
    // file, so every one of them would otherwise replay against a recording that launched it as it was.
    let (cases, _) = load_family("client_setup").expect("golden/client_setup loads");
    let seeds_a_payload: BTreeSet<&str> = cases
        .iter()
        .filter(|c| {
            c.seed_files()
                .keys()
                .any(|path| path.starts_with("steam_store/redist/"))
        })
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(
        twins, seeds_a_payload,
        "every case that seeds a payload is a documented twin delta, and only those"
    );

    for (key, why) in deltas {
        let why = why.as_str().unwrap_or_default();
        let quick = if twins.contains(key.as_str()) {
            "261203-7fy"
        } else if error_percent.contains(key.as_str()) {
            "261203-qas"
        } else {
            "261204-vzf"
        };
        assert!(why.len() > 150, "{key}: the reason is too short to be one");
        assert!(
            why.contains(quick),
            "{key}: the reason does not name quick {quick}"
        );
        assert!(
            !why.contains("/Users/"),
            "{key}: the reason names a real path"
        );
    }

    // The derived case keeps the delta case's seed and runs the same operations; only what it expects
    // differs, and it differs from the recording (not vacuous).
    for case in cases.iter().filter(|c| twins.contains(c.id.as_str())) {
        let derived = replayed_case(case, &cases);
        assert_eq!(derived.seed_files(), case.seed_files(), "{}", case.id);
        let (own, taken) = (case.steps(), derived.steps());
        assert_eq!(own.len(), taken.len(), "{}: the step counts", case.id);
        for (own, taken) in own.iter().zip(&taken) {
            assert_eq!(own.op(), taken.op(), "{}", case.id);
            assert_eq!(own.input(), taken.input(), "{}", case.id);
        }
        assert_ne!(
            case.value["steps"], derived.value["steps"],
            "{}: the delta changes what is expected",
            case.id
        );
    }

    // The error-frame rule, applied to every case of the family, changes exactly the error-percent deltas,
    // and in each of them only the percent of one error frame in step 0, to the last running percent.
    let changed: BTreeSet<&str> = cases
        .iter()
        .filter(|c| error_frame_keeps_last_percent(c).value != c.value)
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(
        changed, error_percent,
        "the error-frame rule changes exactly the documented error-percent deltas"
    );
    for case in cases
        .iter()
        .filter(|c| error_percent.contains(c.id.as_str()))
    {
        let id = &case.id;
        let derived = error_frame_keeps_last_percent(case);
        assert_eq!(derived.seed_files(), case.seed_files(), "{id}");
        assert_eq!(derived.value["seed"], case.value["seed"], "{id}");
        let (own, taken) = (case.steps(), derived.steps());
        assert_eq!(own.len(), taken.len(), "{id}: the step counts");
        for (index, (own, taken)) in own.iter().zip(&taken).enumerate() {
            assert_eq!(own.op(), taken.op(), "{id} step {index}");
            assert_eq!(own.input(), taken.input(), "{id} step {index}");
            assert_eq!(own.result(), taken.result(), "{id} step {index}");
            assert_eq!(own.outcomes(), taken.outcomes(), "{id} step {index}");
            let (own_emits, taken_emits) = (own.emits(), taken.emits());
            assert_eq!(own_emits.len(), taken_emits.len(), "{id} step {index}");
            let differing: Vec<(&Value, &Value)> = own_emits
                .iter()
                .zip(&taken_emits)
                .filter(|(a, b)| a != b)
                .collect();
            if index != 0 {
                assert!(differing.is_empty(), "{id} step {index}: only step 0 moves");
                continue;
            }
            assert_eq!(differing.len(), 1, "{id}: exactly one frame moves");
            let (recorded, expected) = differing[0];
            assert_eq!(recorded["channel"], "steamSetupDownloadProgress", "{id}");
            assert_eq!(recorded["args"][0]["state"], "error", "{id}");
            let mut unmoved = expected.clone();
            unmoved["args"][0]["percent"] = recorded["args"][0]["percent"].clone();
            assert_eq!(&unmoved, recorded, "{id}: only the percent moves");
            assert_eq!(recorded["args"][0]["percent"], 0, "{id}: recorded percent");
            assert_eq!(expected["args"][0]["percent"], 25, "{id}: derived percent");
        }
    }

    // The invalid-appId rule, applied to every case of the family, changes exactly the invalid-app-id deltas,
    // and in each of them every step, and in every step only the reply's status, from needs-install to
    // invalid-app-id.
    let changed: BTreeSet<&str> = cases
        .iter()
        .filter(|c| invalid_app_id_has_its_own_status(c).value != c.value)
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(
        changed, invalid_app_id,
        "the invalid-appId rule changes exactly the documented invalid-app-id deltas"
    );
    for case in cases
        .iter()
        .filter(|c| invalid_app_id.contains(c.id.as_str()))
    {
        let id = &case.id;
        let derived = invalid_app_id_has_its_own_status(case);
        assert_eq!(derived.seed_files(), case.seed_files(), "{id}");
        assert_eq!(derived.value["seed"], case.value["seed"], "{id}");
        let (own, taken) = (case.steps(), derived.steps());
        assert_eq!(own.len(), taken.len(), "{id}: the step counts");
        assert!(!own.is_empty(), "{id}: the case has steps");
        for (index, (own, taken)) in own.iter().zip(&taken).enumerate() {
            assert_eq!(own.op(), taken.op(), "{id} step {index}");
            assert_eq!(own.input(), taken.input(), "{id} step {index}");
            assert_eq!(own.emits(), taken.emits(), "{id} step {index}");
            assert_eq!(own.outcomes(), taken.outcomes(), "{id} step {index}");
            let (recorded, expected) = (own.result(), taken.result());
            assert_ne!(recorded, expected, "{id} step {index}: every step moves");
            let mut unmoved = expected.clone();
            unmoved["status"] = recorded["status"].clone();
            assert_eq!(
                &unmoved, recorded,
                "{id} step {index}: only the status moves"
            );
            assert_eq!(
                recorded["status"], "needs-install",
                "{id} step {index}: recorded status"
            );
            assert_eq!(
                expected["status"], "invalid-app-id",
                "{id} step {index}: derived status"
            );
        }
    }
}
