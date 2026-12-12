//! The Rust replay of `golden/library` for the boot `init--` cases (92-09 recorded them from the real `GOGLibraryManager.init`, D-13,
//! D-18), through `gamelib_gog::boot`, over the rig in `library_golden/mod.rs`. 92-18 replays the refresh, overlay and mac-arch
//! cases and 92-19 the library reads; this binary replays [`PREFIXES_92_20`] (14 cases).
//!
//! **How the TS boot maps onto the Rust op.** The TS `init` ran offline, registered the two online legs with `runOnceWhenOnline`
//! and the Mac arch sweep with a timer, and the recording then set the monitor online and ran each registered callback. The Rust
//! boot op is [`boot::init`] (refresh, the manifests folder, the online legs when online, the sweep) and the legs it owes when
//! offline are [`boot::restore_manifests`] and [`boot::redist_check`] (what [`boot::when_online`] runs). So a case runs offline,
//! notes the registrations in the recording's words, goes online and runs the two legs in turn, noting `online callback #n`
//! between them. The notes are the replay's; every runner call, request, log line and store write in between is Rust's own.
//! The download queue is not Rust's (Decision 4): a redist update that is due is the queue element the op answers, and the replay
//! notes the two `getDownloadQueue` calls the TS made for it.
//!
//! **Deltas.** `golden/library/deltas.json` names every deliberate difference: 92-18's D-09 (the Warning for an installed game
//! whose folder the case does not create, extended here to the `init--` cases that seed one) and the two parse-failure lines this
//! plan adds. A difference whose delta has not been written yet is held in [`PENDING_DELTAS`] and printed as `pending delta`.
//!
//! A comparison is proved able to fail by the replays of 92-18 and 92-19 over the same rig; this file adds the behavior tests of
//! the boot op (bounded by the token and by its time, no partial manifest, the Mac arch probe).

mod library_golden;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::shutdown::ExitBudget;
use gamelib_gog::auth::credentials;
use gamelib_gog::boot::mac_arch::{self, Candidate};
use gamelib_gog::boot::{self, MacArchProbe, MacArchVerdict, BOOT_INIT_TIMEOUT};
use gamelib_gog::ctx::Platform;
use gamelib_gog::dispatch;
use gamelib_gog::http::{Http, HttpFuture, Request};
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_store::json::Json;
use library_golden::{
    owner_of, replay_case, BoxFut, CaseHooks, Driven, Expect, Owner, Rig, PREFIXES_92_20,
};
use serde_json::{json, Map, Value};

/// How many cases 92-20 replays: the 14 `init--` cases (`PREFIXES_92_20`, measured).
const INIT_FLOOR: usize = 14;

/// A difference held out of the replay until its delta is written: the case and the facet it skips. Empty when the plan is done.
const PENDING_DELTAS: &[(&str, &str)] = &[];

/// The Warning the overlay writes when an installed game becomes missing, up to the app name.
const MISSING_FOLDER_LINE: &str = "gog library: install folder missing for ";

/// The recorded stand-in for V8's parse error text.
const PARSE_ERROR: &str = "<JSON_PARSE_ERROR excerpt=yes>";

/// Delta `gog-manifest-restore-parse-failure-logs-length-only`: the case whose recorded line quotes V8's excerpt of `gogdl import`'s
/// stdout.
const RESTORE_PARSE_CASES: &[&str] = &["init--darwin--import-unparseable"];

/// Delta `gog-redist-check-parse-failure-logs-length-only`: the case whose recorded line quotes V8's excerpt of the redist manifest.
const REDIST_PARSE_CASES: &[&str] = &["init--darwin--redist-manifest-unreadable"];

/// Delta `gog-library-reconciles-install-state-and-marks-missing-folder` (D-09): the `init--` cases that seed an installed record
/// whose install folder the case does not create. Each logs the one Warning when the overlay loads and the game becomes missing,
/// which the recording (made before the mark) does not hold.
const D09_CASES: &[&str] = &[
    "init--darwin--import-unparseable",
    "init--darwin--linux-install-skip",
    "init--darwin--manifest-exists-skip",
    "init--darwin--manifest-restore-gen1",
    "init--darwin--manifest-restore-gen2",
    "init--darwin--no-current-build",
    "init--darwin--order",
    "init--linux--mac-arch-candidates",
    "init--win32--mac-arch-candidates",
];

/// The runner host argument the CLI appends to a host op.
fn host_arg() -> Value {
    json!({ "env": {}, "path": "" })
}

fn read_cases() -> Vec<(String, Value)> {
    golden_cases("library")
        .into_iter()
        .filter(|(name, _)| owner_of(name) == Some(Owner::P92_20))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// The entry
// ---------------------------------------------------------------------------------------------------------

/// Runs `init()` offline, as the oracle did, then (when the case says so) the two online callbacks in order.
async fn drive(rig: &Rig, name: &str, case: &Value) -> Result<Driven, String> {
    let ctx = &rig.ctx;
    let host = rig.host();
    let run_callbacks = case["input"]["args"]["runCallbacks"] == true;
    // The oracle's `init` ran with the monitor offline and flipped it later.
    ctx.launch.engine.set_online(false);
    rig.trace.note("call refresh");
    let outcome = boot::init(ctx, &host, None)
        .await
        .ok_or_else(|| format!("{name}: the boot op was cut short"))?;
    let folder = if ctx.paths.manifests_dir.exists() {
        "present"
    } else {
        "absent"
    };
    for n in 1..=2 {
        rig.trace.note(format!(
            "runOnceWhenOnline #{n} (manifests folder {folder})"
        ));
    }
    rig.trace.note("scheduleMacArchSweep gog");
    let mut extra = Map::new();
    extra.insert(
        "macArchSweep".to_string(),
        json!({
            "runner": "gog",
            "candidates": outcome.mac_arch_candidates.iter().map(Candidate::to_value).collect::<Vec<_>>(),
        }),
    );
    extra.insert("onlineCallbacks".to_string(), json!(2));
    let mut used_queue = false;
    if run_callbacks {
        ctx.launch.engine.set_online(true);
        rig.trace.note("online callback #1");
        boot::restore_manifests(ctx, &host).await;
        rig.trace.note("online callback #2");
        if boot::redist_check(ctx).await.is_some() {
            // `pushRedistUpdateToQueue`: the queue is asked twice (what is queued, then to queue the element).
            rig.trace.note("getDownloadQueue");
            rig.trace.note("getDownloadQueue");
            used_queue = true;
        }
    }
    extra.insert("usedDownloadQueue".to_string(), json!(used_queue));
    Ok(Driven {
        result: Value::Null,
        extra,
        rust_calls: 0,
    })
}

fn drive_boxed<'a>(
    rig: &'a Rig,
    name: &'a str,
    case: &'a Value,
) -> BoxFut<'a, Result<Driven, String>> {
    Box::pin(drive(rig, name, case))
}

// ---------------------------------------------------------------------------------------------------------
// What a case is expected to show
// ---------------------------------------------------------------------------------------------------------

/// The installed records a case seeds whose folder the case does not create (`dirs`, or a file under it), by app name, once each.
fn seeded_missing_folders(case: &Value) -> Vec<String> {
    let seed = &case["input"]["seed"];
    let dirs: Vec<&str> = seed["dirs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let files: Vec<&str> = seed["files"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, _)| path.as_str())
        .collect();
    let mut seen: Vec<String> = Vec::new();
    for record in seed["installed"].as_array().into_iter().flatten() {
        let Some(app) = record["appName"].as_str().filter(|a| !a.is_empty()) else {
            continue;
        };
        let Some(path) = record["install_path"].as_str().filter(|p| !p.is_empty()) else {
            continue;
        };
        let exists = dirs.contains(&path)
            || files
                .iter()
                .any(|file| file.starts_with(&format!("{path}/")));
        if !exists && !seen.iter().any(|s| s == app) {
            seen.push(app.to_string());
        }
    }
    seen
}

/// Delta D-09: every installed record the case seeds whose folder the case does not create is one Warning Rust writes beyond the
/// recording's lines. A case that seeds one and is not named by the delta fails.
fn missing_folder_warnings(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    for app in seeded_missing_folders(case) {
        if !D09_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: an installed game with no folder that no delta names: {app}"
            ));
        }
        expected.extra_logs.push((
            "warning".to_string(),
            "Gog".to_string(),
            format!("{MISSING_FOLDER_LINE}{app}"),
        ));
    }
    Ok(())
}

/// The UTF-16 length of the trimmed stdout the case's `index`th scripted reply prints (what the runner hands the parser). The
/// replies of these cases are recorded transcripts or synthetic chunks.
fn scripted_stdout_length(case: &Value, index: usize) -> Option<usize> {
    let chunks = case["reply"][index]["chunks"].as_array()?;
    let text: String = chunks
        .iter()
        .filter(|chunk| chunk["pipe"] == "stdout")
        .filter_map(|chunk| chunk["text"].as_str())
        .collect();
    Some(
        text.trim_matches(gamelib_log::format::is_js_space)
            .encode_utf16()
            .count(),
    )
}

/// Delta `gog-manifest-restore-parse-failure-logs-length-only`: the recorded `Unable to get data of <app>: <parse error>` line is
/// expected as the length of `gogdl import`'s stdout (the second scripted reply), never as text of it. A parse-error line in a case
/// no delta names fails.
fn restore_parse_failure(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    for line in &mut expected.logs {
        if !line.text.starts_with("Unable to get data of ") || !line.text.contains(PARSE_ERROR) {
            continue;
        }
        if !RESTORE_PARSE_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: a parse error line that no delta names: {}",
                line.text
            ));
        }
        let length = scripted_stdout_length(case, 1)
            .ok_or_else(|| format!("{name}: logs: a parse error line with no import behind it"))?;
        line.text = line
            .text
            .replace(PARSE_ERROR, &format!("stdoutLength: {length}"));
    }
    Ok(())
}

/// Delta `gog-redist-check-parse-failure-logs-length-only`: the recorded `Failed to read gog redist manifest <parse error>` line is
/// expected as the length of the manifest's text (the seeded file), never as text of it.
fn redist_parse_failure(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    for line in &mut expected.logs {
        if !line.text.starts_with("Failed to read gog redist manifest ")
            || !line.text.contains(PARSE_ERROR)
        {
            continue;
        }
        if !REDIST_PARSE_CASES.contains(&name) {
            return Err(format!(
                "{name}: logs: a parse error line that no delta names: {}",
                line.text
            ));
        }
        let text = case["input"]["seed"]["files"]["<TOOLS>/redist/gog/.gogdl-redist-manifest"]
            .as_str()
            .ok_or_else(|| {
                format!("{name}: logs: a parse error line with no manifest behind it")
            })?;
        let length = text.encode_utf16().count();
        line.text = format!("Failed to read gog redist manifest manifestLength: {length}");
    }
    Ok(())
}

fn expect(name: &str, case: &Value, expected: &mut Expect) -> Result<(), String> {
    restore_parse_failure(name, case, expected)?;
    redist_parse_failure(name, case, expected)?;
    missing_folder_warnings(name, case, expected)?;
    for (pending, facet) in PENDING_DELTAS {
        if *pending == name {
            expected.pending.push(facet);
        }
    }
    Ok(())
}

fn hooks() -> CaseHooks {
    CaseHooks {
        drive: drive_boxed,
        expect,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_partition_gives_this_binary_fourteen_init_cases() {
    assert_eq!(PREFIXES_92_20, &["init--"]);
    assert_eq!(read_cases().len(), INIT_FLOOR, "92-20's cases, measured");
    let (count, floor) = manifest_of(&golden_dir("library"));
    assert_eq!(golden_cases("library").len(), count);
    assert_eq!(floor, 93, "the manifest floor is never lowered");
}

/// Nothing is held out of the replay: every difference is a named delta with its reason.
#[test]
fn pending_deltas_is_empty() {
    assert!(PENDING_DELTAS.is_empty(), "{PENDING_DELTAS:?}");
}

/// D-09: the cases `D09_CASES` names are exactly the `init--` ones that seed an installed record with no folder behind it.
#[test]
fn the_d09_list_names_the_cases_that_seed_an_installed_game_with_no_folder() {
    let found: Vec<String> = read_cases()
        .into_iter()
        .filter(|(_, case)| !seeded_missing_folders(case).is_empty())
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, D09_CASES);
}

/// The two parse-failure deltas name exactly the cases whose recorded logs hold a JS parse error.
#[test]
fn the_parse_failure_deltas_name_the_cases_whose_recorded_logs_hold_a_parse_error() {
    let with = |lead: &'static str| -> Vec<String> {
        read_cases()
            .into_iter()
            .filter(|(_, case)| {
                case["logs"].as_array().into_iter().flatten().any(|l| {
                    l["text"]
                        .as_str()
                        .is_some_and(|t| t.starts_with(lead) && t.contains(PARSE_ERROR))
                })
            })
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(with("Unable to get data of "), RESTORE_PARSE_CASES);
    assert_eq!(
        with("Failed to read gog redist manifest "),
        REDIST_PARSE_CASES
    );
}

/// One family count: every `init--` case, at the floor.
#[tokio::test(start_paused = true)]
async fn golden_library_replays_every_init_case_at_the_floor() {
    let cases = read_cases();
    let mut compared = 0;
    for (name, case) in &cases {
        replay_case(name, case, &hooks())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        compared += 1;
    }
    assert_eq!(compared, cases.len());
    assert_floor("library init", compared, INIT_FLOOR);
}

/// A comparison that cannot fail proves nothing: an `init--` case with one field edited fails, naming the case and the field.
#[tokio::test(start_paused = true)]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = read_cases();
    let find = |wanted: &str| {
        cases
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, case)| case.clone())
            .unwrap_or_else(|| panic!("{wanted}"))
    };
    let name = "init--darwin--manifest-restore-gen1";
    let good = find(name);
    replay_case(name, &good, &hooks()).await.expect("unedited");

    let mut edited = good.clone();
    edited["logs"][0]["text"] = json!("Checking for existing gog manifests!");
    let error = replay_case(name, &edited, &hooks()).await.unwrap_err();
    assert!(error.contains(name) && error.contains("logs"), "{error}");

    let mut edited = good.clone();
    edited["timeline"][5] = json!("scheduleMacArchSweep legendary");
    let error = replay_case(name, &edited, &hooks()).await.unwrap_err();
    assert!(
        error.contains(name) && error.contains("timeline"),
        "{error}"
    );

    let mut edited = good;
    edited["extra"]["usedDownloadQueue"] = json!(false);
    let error = replay_case(name, &edited, &hooks()).await.unwrap_err();
    assert!(error.contains(name) && error.contains("extra"), "{error}");
}

// ---------------------------------------------------------------------------------------------------------
// The boot op: bounded, no partial manifest
// ---------------------------------------------------------------------------------------------------------

fn case_named(name: &str) -> Value {
    read_cases()
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c)
        .unwrap_or_else(|| panic!("{name}"))
}

/// An `Http` that never answers.
struct NeverAnswers;

impl Http for NeverAnswers {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        Box::pin(std::future::pending())
    }
}

/// An `Http` that holds the builds request of a manifest restore and refuses every other (so the refresh before it ends).
struct HoldsBuilds;

impl Http for HoldsBuilds {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        if request.url.contains("/builds") {
            return Box::pin(std::future::pending());
        }
        Box::pin(async { Err(gamelib_gog::http::HttpError::Network("refused".to_string())) })
    }
}

/// A runner whose `gogdl auth` answers a token and whose every other run is held until the end of time.
struct HoldsImport {
    entered: AtomicUsize,
}

impl GogRunner for HoldsImport {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        _sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            if args.command_parts.iter().any(|part| part == "auth") {
                return ExecResult {
                    stdout: r#"{"access_token":"tok-PLANTED-20","refresh_token":"r","user_id":"u","expires_in":3600}"#.to_string(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                };
            }
            self.entered.fetch_add(1, Ordering::SeqCst);
            std::future::pending().await
        })
    }
}

/// A rig of the gen-1 restore case, online, whose `Balrum` has no manifest yet.
fn restore_rig() -> Rig {
    let name = "init--darwin--manifest-restore-gen1";
    let case = case_named(name);
    let rig = library_golden::build_rig(name, &case).expect("the rig");
    rig.ctx.launch.engine.set_online(true);
    rig
}

async fn settle() {
    for _ in 0..40 {
        tokio::task::yield_now().await;
    }
}

/// No manifest, finished or partial, and no temporary file, is in the folder.
fn manifests_folder_is_empty(rig: &Rig) -> bool {
    std::fs::read_dir(&rig.ctx.paths.manifests_dir)
        .map(|entries| entries.count() == 0)
        .unwrap_or(true)
}

#[tokio::test(start_paused = true)]
async fn a_held_import_ends_with_the_token_inside_the_drain_budget_and_leaves_no_manifest() {
    let rig = restore_rig();
    let held = Arc::new(HoldsImport {
        entered: AtomicUsize::new(0),
    });
    let ctx = rig.ctx.clone().with_runner(held.clone());
    let host = rig.host();
    let task = {
        let ctx = ctx.clone();
        tokio::spawn(async move { boot::init_bounded(&ctx, &host, None, BOOT_INIT_TIMEOUT).await })
    };
    while held.entered.load(Ordering::SeqCst) == 0 {
        settle().await;
    }
    ctx.shutdown().token().cancel();
    let done = tokio::time::timeout(ExitBudget::DEFAULT.drain_budget(), task)
        .await
        .expect("the boot op ends within the drain budget")
        .expect("the task");
    assert!(!done, "a cut boot op is not completed");
    assert!(
        ctx.shutdown().drain(Duration::from_millis(1)).is_empty(),
        "gog-boot is released"
    );
    assert!(manifests_folder_is_empty(&rig));
}

#[tokio::test(start_paused = true)]
async fn a_held_request_ends_with_the_token_and_a_held_one_ends_at_the_bound() {
    // The token, over the builds request of the restore.
    let rig = restore_rig();
    let ctx = rig.ctx.clone().with_http(Arc::new(HoldsBuilds));
    let host = rig.host();
    let task = {
        let (ctx, host) = (ctx.clone(), host.clone());
        tokio::spawn(async move { boot::init_bounded(&ctx, &host, None, BOOT_INIT_TIMEOUT).await })
    };
    // The auth run, the import run, then the builds request that is held.
    for _ in 0..20 {
        settle().await;
    }
    ctx.shutdown().token().cancel();
    let done = tokio::time::timeout(ExitBudget::DEFAULT.drain_budget(), task)
        .await
        .expect("the boot op ends within the drain budget")
        .expect("the task");
    assert!(!done);
    settle().await;
    assert_eq!(
        ctx.shutdown().drain(Duration::from_millis(1)),
        Vec::<&str>::new()
    );
    assert!(manifests_folder_is_empty(&rig));

    // The bound: nothing cancels it, so it ends when the time does.
    let rig = restore_rig();
    let ctx = rig.ctx.clone().with_http(Arc::new(NeverAnswers));
    let started = tokio::time::Instant::now();
    let done = boot::init_bounded(&ctx, &rig.host(), None, Duration::from_secs(7)).await;
    assert!(!done);
    assert_eq!(started.elapsed(), Duration::from_secs(7));
    // The boot op holds nothing once it is cut. The refresh it started is the library's one shared flight: it is not the boot
    // op's to end (a caller that stops waiting leaves it, as the TS did), and the token ends it with the exit.
    let held = ctx.shutdown().drain(Duration::from_millis(1));
    assert!(!held.contains(&"gog-boot"), "{held:?}");
    assert!(manifests_folder_is_empty(&rig));
}

#[tokio::test(start_paused = true)]
async fn the_ops_answer_the_outcome_and_never_a_token() {
    let rig = restore_rig();
    let answer = dispatch("gog_boot_init", &[host_arg()], &rig.ctx)
        .await
        .expect("the boot op answers");
    assert_eq!(answer["completed"], true);
    assert_eq!(answer["online"], true);
    assert_eq!(answer["onlineLegs"], "done");
    assert_eq!(
        answer["macArchCandidates"].as_array().map(Vec::len),
        Some(1)
    );
    assert!(!answer.to_string().contains("access_token"), "{answer}");
    let again = dispatch("gog_boot_when_online", &[host_arg()], &rig.ctx)
        .await
        .expect("the online legs answer");
    assert_eq!(again["manifestsRestored"], 0, "the manifest exists now");
    let bad = dispatch("gog_boot_init", &[json!(1)], &rig.ctx).await;
    assert_eq!(bad, Err("gog_boot_init:bad-args".to_string()));
}

/// The boot reads the signed-in user's details again at the online transition (the GOG leg of `reconcileStoreUsersWhenOnline`).
#[tokio::test(start_paused = true)]
async fn the_user_is_reconciled_when_online_and_signed_in() {
    struct Spy {
        hosts: Mutex<Vec<String>>,
    }
    impl Http for Spy {
        fn send(&self, request: Request) -> HttpFuture<'_> {
            let host = request
                .url
                .trim_start_matches("https://")
                .split('/')
                .next()
                .unwrap_or_default()
                .to_string();
            self.hosts.lock().unwrap().push(host);
            Box::pin(async { Err(gamelib_gog::http::HttpError::Network("refused".to_string())) })
        }
    }
    let name = "init--darwin--redist-no-manifest";
    let case = case_named(name);
    let rig = library_golden::build_rig(name, &case).expect("the rig");
    let spy = Arc::new(Spy {
        hosts: Mutex::new(Vec::new()),
    });
    let ctx = rig.ctx.clone().with_http(spy.clone());
    boot::reconcile_user(&ctx, &rig.host()).await;
    assert_eq!(spy.hosts.lock().unwrap().as_slice(), ["users.gog.com"]);
    // Signed out, nothing is asked.
    gamelib_gog::stores::store(&ctx, gamelib_gog::stores::GogStore::Config)
        .unwrap()
        .set("isLoggedIn", Json::Bool(false))
        .unwrap();
    boot::reconcile_user(&ctx, &rig.host()).await;
    assert_eq!(spy.hosts.lock().unwrap().len(), 1);
}

// ---------------------------------------------------------------------------------------------------------
// The Mac arch sweep
// ---------------------------------------------------------------------------------------------------------

/// A scripted probe: counts every title it is asked about and answers `verdict`.
struct Scripted {
    asked: Mutex<Vec<String>>,
    verdict: Option<MacArchVerdict>,
}

impl MacArchProbe for Scripted {
    fn verdict<'a>(
        &'a self,
        app_name: &'a str,
        _install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>> {
        assert!(executable.is_none(), "a GOG candidate has no executable");
        self.asked.lock().unwrap().push(app_name.to_string());
        let verdict = self.verdict;
        Box::pin(async move { verdict })
    }
}

fn installed_osx(rig: &Rig, count: usize) {
    let mut state = rig.ctx.library().lock();
    for n in 0..count {
        let app = format!("30000{n:02}");
        let install = Json::from(json!({
            "appName": app, "install_path": format!("<HOME>/Games/{app}"), "platform": "osx",
        }));
        state.installed_games.insert(app.clone(), install);
        state.library.insert(
            app.clone(),
            Json::from(json!({ "app_name": app, "title": format!("Game {n}"), "runner": "gog" })),
        );
    }
    let windows = Json::from(json!({
        "appName": "4000000", "install_path": "<HOME>/Games/4000000", "platform": "windows",
    }));
    state.installed_games.insert("4000000".to_string(), windows);
}

#[tokio::test(start_paused = true)]
async fn the_sweep_probes_at_most_twenty_unrecorded_mac_titles_and_records_and_applies_each_verdict(
) {
    let rig = restore_rig();
    installed_osx(&rig, 25);
    // 25 osx titles are candidates, the windows one never.
    let all = mac_arch::candidates(&rig.ctx);
    assert_eq!(all.len(), 25);
    assert!(all.iter().all(|c| c.app_name != "4000000"));
    let probe = Scripted {
        asked: Mutex::new(Vec::new()),
        verdict: Some(MacArchVerdict::Bits64),
    };
    let applied = mac_arch::sweep(&rig.ctx, Some(&probe)).await;
    assert_eq!(applied.len(), mac_arch::MAX_SWEEP_PROBES);
    assert_eq!(probe.asked.lock().unwrap().len(), 20);
    let first = &applied[0].0;
    assert_eq!(mac_arch::recorded(&rig.ctx, first).as_deref(), Some("64"));
    let mac_arch_of = |app: &str| {
        let state = rig.ctx.library().lock();
        state
            .library
            .get(app)
            .and_then(|entry| entry.get("mac_arch"))
            .and_then(Json::as_str)
            .map(str::to_string)
    };
    // The verdict reached the library entry (`applyGogMacArch`), for a title the library holds.
    assert_eq!(mac_arch_of(first).as_deref(), Some("64"));

    // A second sweep skips what is recorded and probes the five that were left.
    let second = Scripted {
        asked: Mutex::new(Vec::new()),
        verdict: None,
    };
    let applied = mac_arch::sweep(&rig.ctx, Some(&second)).await;
    assert!(applied.is_empty(), "an inconclusive probe changes nothing");
    assert_eq!(second.asked.lock().unwrap().len(), 5);
    for asked in second.asked.lock().unwrap().iter() {
        assert!(mac_arch::recorded(&rig.ctx, asked).is_none());
    }
}

#[tokio::test(start_paused = true)]
async fn the_sweep_is_for_a_mac_and_needs_a_probe() {
    let name = "init--linux--mac-arch-candidates";
    let case = case_named(name);
    let rig = library_golden::build_rig(name, &case).expect("the rig");
    assert_eq!(rig.ctx.platform, Platform::Linux);
    let probe = Scripted {
        asked: Mutex::new(Vec::new()),
        verdict: Some(MacArchVerdict::Bits32),
    };
    boot::init(&rig.ctx, &rig.host(), Some(&probe)).await;
    assert!(probe.asked.lock().unwrap().is_empty(), "not a Mac");
    let rig = restore_rig();
    assert!(mac_arch::sweep(&rig.ctx, None).await.is_empty(), "no probe");
}

/// The credentials the legs use are cached by the first leg: one `gogdl auth` however many games are restored.
#[tokio::test(start_paused = true)]
async fn the_restore_asks_for_credentials_once() {
    let rig = restore_rig();
    let before = rig.runner.calls().len();
    boot::restore_manifests(&rig.ctx, &rig.host()).await;
    let calls = rig.runner.calls();
    let auths = calls[before..]
        .iter()
        .filter(|c| c.command_parts.iter().any(|p| p == "auth"))
        .count();
    assert_eq!(auths, 1);
    assert!(credentials::is_fresh(&rig.ctx));
}
