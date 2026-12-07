//! The Rust replay of the Epic status goldens 88.1-02 recorded from the TypeScript (`golden/epic_status`, 70
//! cases): `isEpicServiceOffline` over the recorded exchanges, its pure decision `checkEpicServiceOffline` and
//! `isNetworkLevelFailure`.
//!
//! Every request is served by gamelib-engine's `Replay` over `recorded/epic_status/<case>/exchanges.json`, so
//! no case opens a socket; a request the TS did not make, or a recorded one the Rust did not make, fails the
//! case. The online flag is `EngineCtx.online`, the notification goes through a recording `EngineUi` with the
//! real English catalogue, and the log is a recording `EngineLog`.
//!
//! The documented differences are the keys of `deltas.json`, each required to be used by a case or the test
//! fails:
//! - `epic-status-log-fixed-text` (prohibition 1): the TS logged the error object, so its two log lines end with
//!   a JavaScript error text or an error code. Rust's lines are fixed text with a category (`status(503)`,
//!   `unexpected-response`) and never the status URL. Level, line prefix and count are compared; the suffix is
//!   replaced by the rule below.
//! - `epic-status-major-outage-is-offline` (quick 261129-21o): the TS counted only the literal `major` as
//!   offline, so a `major_outage` component answered online. Rust answers offline with the notification. The 3
//!   `-status-major_outage` cases are compared against that answer in place of the recorded one.
//! - `epic-status-absent-component-warns` (quick 261129-21o): the TS showed the offline notification for a
//!   service the page does not list, then answered online. Rust answers online with no notification and one
//!   fixed warning. The 5 absent cases (4 `isOffline`, 1 `check`) are compared against that in place of the
//!   recorded notification (`check`: callback `absent` in place of `notify`).
//!
//! A count floor lives in this file, so editing the JSON alone cannot lower the bar, and an empty case list
//! fails.
//!
//! The second half of the file replays `golden/check_wine` (88.1-04, 49 cases): `checkWineBeforeLaunch` and
//! `downloadDefaultWine` over [`ScriptedPrepareDeps`] (each wine's validity, the stored release list, the install
//! answer and each discovery are scripted from the case's `input.json`) and a scripted dialog source. Per case it
//! compares the answer, the wine the caller ends up with, the settings writes (which Rust returns as data, never
//! writes), the dialogs with their answers, the per-game log lines, and the in-process calls, the dialogs and the
//! backend log lines in the one order the TS made them (each golden entry carries a `seq` from one counter, so the
//! three are merged by it and compared as one timeline). There are two documented differences in
//! `golden/check_wine/deltas.json`. `discovery-rejection-is-no-wine-found` (quick 261128-tot): the TS let a
//! rejected alternative-wine discovery escape `checkWineBeforeLaunch`, and Rust treats it as no wine found, so the
//! one case that scripts it, `check-alternatives-discovery-rejects`, holds hand-edited outputs over the input the
//! TS recorded. `sonoma-is-darwin-23` (quick 261206-foe): the TS compared the Darwin major to 14, so a Mac on
//! Darwin 14 to 22 got the Game Porting Toolkit; Rust compares to 23 (Sonoma), so the two cases on those releases
//! hold hand-edited Wine-Crossover outputs over the inputs the TS recorded. A documented delta no case uses, or a
//! used one not documented, fails the test. The backend log
//! lines are compared by level and text; the line
//! prefix (`Backend`) is the shell log's, not the crate's.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::fetch::{
    DownloadOutcome, Fetch, FetchError, FetchFuture, FetchRequest, FetchResponse, Progress, Replay,
};
use gamelib_engine::sinks::EngineLog;
use gamelib_engine::testing::{RecordingLog, RecordingUi, UiEvent};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::types::Runner;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::check_wine::{
    check_wine_before_launch, download_default_wine, CheckWineArgs,
};
use gamelib_launch::prepare::deps::testing::{Call, ScriptedPrepareDeps};
use gamelib_launch::prepare::dialogs::testing::{ScriptedDialogs, UnansweredDialogs};
use gamelib_launch::prepare::dialogs::LaunchDialogs;
use gamelib_launch::prepare::epic::{
    check_epic_service_offline, epic_service_offline, Callback, Check, EpicService, StatusFailure,
};
use gamelib_launch::prepare::launch::RunnerArg;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::{WineHost, WineInstallation};
use serde_json::{json, Value};

/// `golden/epic_status` holds 70 cases, the MANIFEST floor; a later edit may raise this, never lower it.
const EPIC_STATUS_FLOOR: usize = 70;

/// `golden/check_wine` holds 49 cases, the MANIFEST floor; a later edit may raise this, never lower it.
const CHECK_WINE_FLOOR: usize = 49;

/// The `call` kinds of `golden/check_wine` this file replays. The test fails when `cases.json` holds a kind that
/// is not listed, so a new kind cannot be counted without being compared.
const CHECK_WINE_CALLS: [&str; 2] = ["check", "download"];

/// The deltas `golden/check_wine/deltas.json` documents.
const NO_WINE_FOUND_DELTA: &str = "discovery-rejection-is-no-wine-found";
/// The Sonoma threshold delta: a mac case on Darwin 14 to 22 installs Wine-Crossover (quick 261206-foe).
const SONOMA_DARWIN_23_DELTA: &str = "sonoma-is-darwin-23";

/// The Darwin major of a check_wine input's `osRelease`: the text before the first `.`, as a number.
fn darwin_major(input: &Value) -> Option<u64> {
    input["osRelease"]
        .as_str()
        .and_then(|release| release.split('.').next())
        .and_then(|major| major.trim().parse::<u64>().ok())
}

/// Whether a check_wine input is a mac case on a Darwin release the old threshold (14) took for Sonoma.
fn is_pre_sonoma_mac(input: &Value) -> bool {
    input["platform"] == "mac"
        && darwin_major(input).is_some_and(|major| (14..=22).contains(&major))
}

/// The `call.op` kinds this file replays. The test fails when `cases.json` holds a kind that is not listed, so
/// a new kind cannot be counted without being compared.
const HANDLED_OPS: [&str; 3] = ["isOffline", "networkLevel", "check"];

/// The version the oracle's requests carried in their `User-Agent` (`GameLib/oracle (+...)`).
const ORACLE_VERSION: &str = "oracle";

/// The delta this slice records: the log lines carry fixed text, not the JavaScript error.
const FIXED_TEXT_DELTA: &str = "epic-status-log-fixed-text";

/// quick 261129-21o: a `major_outage` component is offline (the TS answered online).
const MAJOR_OUTAGE_DELTA: &str = "epic-status-major-outage-is-offline";

/// quick 261129-21o: an absent component warns once and shows no notification (the TS notified).
const ABSENT_DELTA: &str = "epic-status-absent-component-warns";

/// Every delta reason this quick adds opens with this prefix.
const QUICK_PREFIX: &str = "quick 261129-21o:";

/// The notification body of `epic.offline-notification-body` in the English catalogue.
const OFFLINE_BODY: &str = "Online services may not work fully as Epic Games servers are offline!";

/// The codes `EPIC_NETWORK_ERROR_CODES` of `epicServiceStatus.ts` lists, which make a plain errno-style object a
/// network-level failure.
const LISTED_CODES: [&str; 11] = [
    "ENOTFOUND",
    "EAI_AGAIN",
    "ECONNREFUSED",
    "ECONNRESET",
    "ETIMEDOUT",
    "ECONNABORTED",
    "ENETUNREACH",
    "EHOSTUNREACH",
    "ENETDOWN",
    "EHOSTDOWN",
    "ERR_NETWORK",
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn golden_dir() -> PathBuf {
    fixtures().join("golden/epic_status")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap_or_else(|e| panic!("{path:?}: {e}")))
        .unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// A case list is usable only at or above its floor: an empty or shrunken list is an error, so the replay
/// cannot pass by iterating nothing.
fn check_floor(what: &str, count: usize, floor: usize) -> Result<(), String> {
    if count < floor {
        return Err(format!(
            "{what}: scanned {count}, below the floor of {floor}"
        ));
    }
    Ok(())
}

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales")
}

/// The replay with one translation: a recorded transport failure whose code is `ERR_CANCELED` is the seam's
/// `Aborted` (a cancelled request), where every other recorded code is `Network`. The replay itself carries no
/// code, and the check treats a cancelled request as not unreachable.
struct CodeMappedReplay {
    inner: Arc<Replay>,
    cancelled: bool,
}

impl Fetch for CodeMappedReplay {
    fn get(&self, req: FetchRequest) -> FetchFuture<'_, Result<FetchResponse, FetchError>> {
        Box::pin(async move {
            match self.inner.get(req).await {
                Err(FetchError::Network) if self.cancelled => Err(FetchError::Aborted),
                other => other,
            }
        })
    }

    fn download<'a>(
        &'a self,
        _req: FetchRequest,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(Progress) + Send + Sync),
        _cancel: CancellationToken,
    ) -> FetchFuture<'a, Result<DownloadOutcome, FetchError>> {
        Box::pin(async { Err(FetchError::Network) })
    }
}

/// Whether the case's recorded exchange is a transport failure with the code `ERR_CANCELED`.
fn recorded_cancel(exchanges: &Path) -> bool {
    read_json(&exchanges.join("exchanges.json"))
        .as_array()
        .is_some_and(|list| {
            list.iter()
                .any(|e| e["networkError"] == true && e["errorCode"] == "ERR_CANCELED")
        })
}

/// A context over a fake HOME whose fetch is the replay, with the recording sinks.
struct Rig {
    _home: FakeHome,
    _exchanges: tempfile::TempDir,
    ctx: LaunchCtx,
    ui: Arc<RecordingUi>,
    log: Arc<RecordingLog>,
    replay: Arc<Replay>,
}

impl Rig {
    fn new(case: &str, online: bool) -> Rig {
        let home = FakeHome::new("launch-epic-");
        let root = home.root().to_path_buf();
        let app_folder = root.join(".config").join("GameLib");
        // A case that recorded no request (the monitor is down) replays an empty list, so any request fails it.
        let exchanges = tempfile::tempdir().unwrap();
        let source = fixtures().join("recorded/epic_status").join(case);
        if source.is_dir() {
            for entry in std::fs::read_dir(&source).unwrap() {
                let entry = entry.unwrap();
                std::fs::copy(entry.path(), exchanges.path().join(entry.file_name())).unwrap();
            }
        } else {
            std::fs::write(exchanges.path().join("exchanges.json"), "[]").unwrap();
        }
        let replay = Arc::new(Replay::from_case(exchanges.path()).unwrap());
        let fetch = Arc::new(CodeMappedReplay {
            inner: replay.clone(),
            cancelled: recorded_cancel(exchanges.path()),
        });
        let ui = Arc::new(RecordingUi::new());
        let log = Arc::new(RecordingLog::new());
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: app_folder.join("tools"),
                user_data: app_folder.clone(),
                app_folder: app_folder.clone(),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        )
        .with_fetch(fetch)
        .with_ui(ui.clone())
        .with_log(log.clone())
        .with_i18n(Arc::new(gamelib_i18n::Catalog::load(&locales_dir(), "en")))
        .with_app_version(ORACLE_VERSION)
        .with_online(online);
        let engine = Arc::new(engine);
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            ORACLE_VERSION,
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), app_folder.join("tools")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Mac,
            InfoPaths {
                app_folder: app_folder.clone(),
                user_data: app_folder,
                temp: root.join("tmp"),
                public_dir: None,
            },
            ORACLE_VERSION.to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        Rig {
            ctx: LaunchCtx::new(engine, knownfix, wine, info),
            _home: home,
            _exchanges: exchanges,
            ui,
            log,
            replay,
        }
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn service_of(name: &str) -> EpicService {
    EpicService::parse(name).unwrap_or_else(|| panic!("unknown service {name}"))
}

/// What the status page said about one asked service, read from a recorded input the way the TS loop did.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// The first object named like the service, with its `status` when that is a string.
    Status(Option<String>),
    /// No component is named like the service.
    Absent,
    /// The TS threw: `components` is not iterable or an entry is `null`.
    Unreadable,
}

fn asked(data: &Value, service: &str) -> Asked {
    let Some(components) = data.as_object().and_then(|object| object.get("components")) else {
        return Asked::Unreadable;
    };
    let entries = match components {
        Value::Array(entries) => entries,
        Value::String(_) => return Asked::Absent,
        _ => return Asked::Unreadable,
    };
    for entry in entries {
        if entry.is_null() {
            return Asked::Unreadable;
        }
        let Some(object) = entry.as_object() else {
            continue;
        };
        if object.get("name").and_then(Value::as_str) == Some(service) {
            return Asked::Status(
                object
                    .get("status")
                    .and_then(Value::as_str)
                    .map(String::from),
            );
        }
    }
    Asked::Absent
}

/// The delta a recorded answer takes, when it takes one.
fn delta_of(asked: &Asked) -> Option<&'static str> {
    match asked {
        Asked::Status(Some(status)) if status == "major_outage" => Some(MAJOR_OUTAGE_DELTA),
        Asked::Absent => Some(ABSENT_DELTA),
        _ => None,
    }
}

/// The decision inputs of a case, as `(data, service)`: an `isOffline` case that is online and replied with a
/// components list gives one, a `check` case gives one per run that resolved with data, any other gives none.
fn decision_inputs(case: &Value) -> Vec<(Value, String)> {
    let call = &case["call"];
    match call["op"].as_str().unwrap() {
        "isOffline" if call["online"] == true && call["reply"]["kind"] == "components" => {
            vec![(
                json!({ "components": call["reply"]["components"] }),
                call["type"].as_str().unwrap().to_string(),
            )]
        }
        "check" => call["runs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|run| {
                let data = run["fetch"].get("resolve")?;
                let service = run["type"].as_str().unwrap_or("Epic Games Store");
                Some((data.clone(), service.to_string()))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The deltas each decision input of the case takes.
fn case_deltas(case: &Value) -> Vec<Option<&'static str>> {
    decision_inputs(case)
        .iter()
        .map(|(data, service)| delta_of(&asked(data, service)))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// isOffline
// ---------------------------------------------------------------------------------------------

/// What the golden says the case's TS logged, as `(level, text)`.
fn golden_log_lines(events: &Value) -> Vec<(String, String)> {
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "backend-log")
        .map(|e| {
            (
                e["level"].as_str().unwrap().to_string(),
                e["text"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// The notifications the golden recorded, as `(title, body)`.
fn golden_notifications(events: &Value) -> Vec<(String, String)> {
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "notification")
        .map(|e| {
            (
                e["title"].as_str().unwrap().to_string(),
                e["body"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// Whether Rust's `got` line is the fixed-text twin of the TS `want` line (`epic-status-log-fixed-text`):
/// the same level, and:
/// - the unreachable warning: the TS named the code (`page ( ENOTFOUND ), treating`), Rust leaves it out;
/// - the error line: the TS appended the JavaScript error, Rust appends a category, and no URL.
fn same_fixed_line(want: &(String, String), got: &(&str, String)) -> bool {
    let level = if want.0 == "warning" { "warn" } else { &want.0 };
    if got.0 != level {
        return false;
    }
    const UNREACHABLE: &str = "Could not reach the Epic status page";
    const ERROR: &str = "Failed to get epic service status with ";
    if want.1.starts_with(UNREACHABLE) {
        let (Some(open), Some(close)) = (want.1.find(" ( "), want.1.find(" ),")) else {
            return false;
        };
        return got.1 == format!("{}{}", &want.1[..open], &want.1[close + 2..]);
    }
    if want.1.starts_with(ERROR) {
        let category = got.1.strip_prefix(ERROR);
        return category.is_some_and(|c| !c.is_empty())
            && !got.1.contains("epicgames")
            && !got.1.contains("://");
    }
    false
}

fn replay_is_offline(case: &Value, deltas_used: &mut BTreeSet<&'static str>) -> Result<(), String> {
    let id = case["id"].as_str().unwrap();
    let call = &case["call"];
    let dir = golden_dir().join("expected").join(id);
    let online = call["online"].as_bool().unwrap();
    let rig = Rig::new(id, online);
    let got = runtime().block_on(epic_service_offline(
        &rig.ctx,
        service_of(call["type"].as_str().unwrap()),
    ));

    let want = read_json(&dir.join("result.json"));
    let events = read_json(&dir.join("events.json"));
    let service = call["type"].as_str().unwrap();
    let delta = case_deltas(case).first().copied().flatten();
    if delta == Some(MAJOR_OUTAGE_DELTA) {
        // The recorded golden holds the TS answer the delta replaces; Rust answers offline with the notice.
        if want != json!(false)
            || !golden_notifications(&events).is_empty()
            || !golden_log_lines(&events).is_empty()
        {
            return Err(format!(
                "{id}: the golden no longer holds the TS answer the delta replaces"
            ));
        }
        let shown = shown_notifications(id, &rig);
        let title = format!("{service} offline");
        if !got || shown != [(title, OFFLINE_BODY.to_string())] || !rig.log.lines().is_empty() {
            return Err(format!(
                "{id}: major outage want true + one notification + no log, got {got} {shown:?} {:?}",
                rig.log.lines()
            ));
        }
        deltas_used.insert(MAJOR_OUTAGE_DELTA);
        return finish_requests(id, &rig, &dir, online);
    }
    if delta == Some(ABSENT_DELTA) {
        // The recorded golden holds the TS answer the delta replaces: online, one notification, no log line.
        let title = format!("{service} offline");
        if want != json!(false)
            || golden_notifications(&events) != [(title, OFFLINE_BODY.to_string())]
            || !golden_log_lines(&events).is_empty()
        {
            return Err(format!(
                "{id}: the golden no longer holds the TS answer the delta replaces"
            ));
        }
        // The wording is this test's own copy, so the replay checks it independently of `absent_line`.
        let line = format!("The Epic status page does not list {service}, treating it as online");
        let lines = rig.log.lines();
        if got
            || !shown_notifications(id, &rig).is_empty()
            || lines.len() != 1
            || lines[0].0 != "warn"
            || lines[0].1 != line
        {
            return Err(format!(
                "{id}: absent want false + no notification + one warn {line:?}, got {got} {:?} {lines:?}",
                shown_notifications(id, &rig)
            ));
        }
        deltas_used.insert(ABSENT_DELTA);
        return finish_requests(id, &rig, &dir, online);
    }
    if want != json!(got) {
        return Err(format!("{id}: result want {want} got {got}"));
    }

    let shown = shown_notifications(id, &rig);
    if golden_notifications(&events) != shown {
        return Err(format!(
            "{id}: notifications want {:?} got {shown:?}",
            golden_notifications(&events)
        ));
    }

    let want_lines = golden_log_lines(&events);
    let got_lines = rig.log.lines();
    if want_lines.len() != got_lines.len() {
        return Err(format!(
            "{id}: log lines want {want_lines:?} got {got_lines:?}"
        ));
    }
    for (want, got) in want_lines.iter().zip(got_lines.iter()) {
        let got = (got.0, got.1.clone());
        if !same_fixed_line(want, &got) {
            return Err(format!("{id}: log line want {want:?} got {got:?}"));
        }
        deltas_used.insert(FIXED_TEXT_DELTA);
    }

    finish_requests(id, &rig, &dir, online)
}

/// The notifications the rig's UI showed, as `(title, body)`.
fn shown_notifications(id: &str, rig: &Rig) -> Vec<(String, String)> {
    rig.ui
        .events()
        .into_iter()
        .map(|event| match event {
            UiEvent::Notify { title, body } => (title, body),
            other => panic!("{id}: an unexpected UI call {other:?}"),
        })
        .collect()
}

/// The request: the golden's `requests.json` is the one GET (or none), and the replay fails on any request
/// the recording does not hold and on any recorded one that was not made.
fn finish_requests(id: &str, rig: &Rig, dir: &Path, online: bool) -> Result<(), String> {
    rig.replay
        .finish()
        .map_err(|problem| format!("{id}: {problem}"))?;
    let requests = read_json(&dir.join("requests.json"));
    let want_requests = requests.as_array().map_or(0, Vec::len);
    let recorded = if online && want_requests > 0 { 1 } else { 0 };
    if want_requests != recorded {
        return Err(format!(
            "{id}: the golden recorded {want_requests} request(s), this replay served {recorded}"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// networkLevel and check
// ---------------------------------------------------------------------------------------------

/// A TS error value (`{k, code?, status?}`) as the failure Rust's fetch seam would have produced.
fn failure_of(input: &Value) -> Option<StatusFailure> {
    let code = input["code"].as_str().unwrap_or_default();
    match input["k"].as_str().unwrap() {
        // An axios error with a request and no response: a transport failure, unless it was cancelled.
        "axios-network" if code == "ERR_CANCELED" => Some(StatusFailure::Cancelled),
        "axios-network" => Some(StatusFailure::NoResponse),
        "axios-http" => Some(StatusFailure::Http(input["status"].as_u64().unwrap() as u16)),
        // Raised before sending: it has no request.
        "axios-config" => Some(StatusFailure::Other("config")),
        // A plain errno-style object counts only with one of the listed codes.
        "errno-object" | "errno-error" if LISTED_CODES.contains(&code) => {
            Some(StatusFailure::NoResponse)
        }
        "errno-object" | "errno-error" | "type-error" | "undefined" | "null" | "string" => {
            Some(StatusFailure::Other("other"))
        }
        other => panic!("unknown error input kind {other}"),
    }
}

fn replay_network_level(case: &Value) -> Result<(), String> {
    let id = case["id"].as_str().unwrap();
    let got: Vec<Value> = case["call"]["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|input| json!(failure_of(input).unwrap().is_network_level()))
        .collect();
    let want = read_json(&golden_dir().join("expected").join(id).join("result.json"));
    if want != Value::Array(got.clone()) {
        return Err(format!("{id}: want {want} got {got:?}"));
    }
    Ok(())
}

fn callback_name(callback: &Callback) -> &'static str {
    match callback {
        Callback::Notify => "notify",
        Callback::Unreachable => "onUnreachable",
        Callback::Error(_) => "onError",
        Callback::Absent => "absent",
    }
}

/// A run that takes a delta: Rust must give the delta's answer, and that answer maps back to the recorded
/// TS pair, which the comparison below then requires the golden to hold.
fn recorded_pair(
    id: &str,
    delta: &'static str,
    check: Check,
    deltas_used: &mut BTreeSet<&'static str>,
) -> Result<Check, String> {
    let want = match delta {
        MAJOR_OUTAGE_DELTA => Check {
            offline: true,
            callback: Some(Callback::Notify),
        },
        ABSENT_DELTA => Check {
            offline: false,
            callback: Some(Callback::Absent),
        },
        other => panic!("{id}: no replay rule for the delta {other}"),
    };
    if check != want {
        return Err(format!("{id}: delta {delta} want {want:?} got {check:?}"));
    }
    deltas_used.insert(delta);
    // The recorded TS pair: the major outage answered online with no callback, an absent component notified.
    Ok(Check {
        offline: false,
        callback: (delta == ABSENT_DELTA).then_some(Callback::Notify),
    })
}

fn replay_check(case: &Value, deltas_used: &mut BTreeSet<&'static str>) -> Result<(), String> {
    let id = case["id"].as_str().unwrap();
    let mut results = Vec::new();
    let mut events = Vec::new();
    for (run, entry) in case["call"]["runs"].as_array().unwrap().iter().enumerate() {
        let service = entry["type"]
            .as_str()
            .map_or(EpicService::default(), service_of);
        let check = if let Some(data) = entry["fetch"].get("resolve") {
            let check = check_epic_service_offline(Ok(data), service);
            match delta_of(&asked(data, service.name())) {
                Some(delta) => recorded_pair(id, delta, check, deltas_used)?,
                None => check,
            }
        } else {
            let failure = failure_of(&entry["fetch"]["reject"]).unwrap();
            check_epic_service_offline(Err(&failure), service)
        };
        results.push(json!(check.offline));
        events.push(json!({ "kind": "run", "run": run }));
        if let Some(callback) = &check.callback {
            events.push(json!({ "kind": "callback", "name": callback_name(callback) }));
        }
    }
    let dir = golden_dir().join("expected").join(id);
    let want = read_json(&dir.join("result.json"));
    if want != Value::Array(results.clone()) {
        return Err(format!("{id}: result want {want} got {results:?}"));
    }
    // The golden's callback events also carry the JavaScript error object; only the name and order compare.
    let want_events: Vec<Value> = read_json(&dir.join("events.json"))
        .as_array()
        .unwrap()
        .iter()
        .map(|e| match e["kind"].as_str().unwrap() {
            "callback" => json!({ "kind": "callback", "name": e["name"] }),
            _ => e.clone(),
        })
        .collect();
    if want_events != events {
        return Err(format!("{id}: events want {want_events:?} got {events:?}"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

#[test]
fn every_golden_epic_status_case_replays() {
    let cases = read_json(&golden_dir().join("cases.json"));
    let cases = cases.as_array().expect("cases.json is an array");
    check_floor("golden epic_status", cases.len(), EPIC_STATUS_FLOOR).unwrap();
    let manifest = read_json(&golden_dir().join("MANIFEST.json"));
    assert_eq!(
        manifest["count"].as_u64().unwrap() as usize,
        cases.len(),
        "MANIFEST count"
    );
    assert!(
        manifest["floor"].as_u64().unwrap() as usize <= EPIC_STATUS_FLOOR,
        "the MANIFEST floor is above the one this file holds"
    );

    let mut failures = Vec::new();
    let mut deltas_used = BTreeSet::new();
    let mut compared = 0usize;
    for case in cases {
        let op = case["call"]["op"].as_str().unwrap();
        assert!(
            HANDLED_OPS.contains(&op),
            "{}: an op this replay does not handle: {op}",
            case["id"]
        );
        let outcome = match op {
            "isOffline" => replay_is_offline(case, &mut deltas_used),
            "networkLevel" => replay_network_level(case),
            _ => replay_check(case, &mut deltas_used),
        };
        compared += 1;
        if let Err(problem) = outcome {
            failures.push(problem);
        }
    }
    println!("golden epic_status: compared {compared} floor {EPIC_STATUS_FLOOR}");
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(compared, cases.len());

    // The delta is documented in the slice, and a delta that no case uses is itself an error.
    let deltas = read_json(&golden_dir().join("deltas.json"));
    let documented: BTreeSet<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let all = BTreeSet::from([FIXED_TEXT_DELTA, MAJOR_OUTAGE_DELTA, ABSENT_DELTA]);
    assert_eq!(
        documented, all,
        "deltas.json documents exactly the deltas this replay applies"
    );
    for delta in &all {
        assert!(
            deltas[*delta].as_str().unwrap().len() > 40,
            "a delta without a reason of its own is not documented"
        );
    }
    for delta in [MAJOR_OUTAGE_DELTA, ABSENT_DELTA] {
        assert!(deltas[delta].as_str().unwrap().starts_with(QUICK_PREFIX));
    }
    assert_eq!(deltas_used, all);
}

/// Each quick 261129-21o delta applies to exactly the cases it names, nothing else in the golden changes, and
/// no `prepare_launch` case takes one (its Epic answers are replayed on unix only, so this pins them here).
#[test]
fn the_epic_status_deltas_name_exactly_the_cases_they_change() {
    let cases = read_json(&golden_dir().join("cases.json"));
    let cases = cases.as_array().unwrap();
    let taking = |delta: &'static str| -> BTreeSet<String> {
        cases
            .iter()
            .filter(|case| case_deltas(case).contains(&Some(delta)))
            .map(|case| case["id"].as_str().unwrap().to_string())
            .collect()
    };
    let majors: BTreeSet<String> = [
        "epic-epic-games-store-status-major_outage",
        "epic-fortnite-status-major_outage",
        "epic-rocket-league-status-major_outage",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(taking(MAJOR_OUTAGE_DELTA), majors);
    let absent: BTreeSet<String> = [
        "epic-epic-games-store-component-absent",
        "epic-fortnite-component-absent",
        "epic-rocket-league-component-absent",
        "epic-epic-games-store-components-empty",
        "epicServiceStatus--checkepicserviceoffline-notifies-and-returns-false-when-the-component-is-absent",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(taking(ABSENT_DELTA), absent);
    assert!(taking(ABSENT_DELTA).is_disjoint(&taking(MAJOR_OUTAGE_DELTA)));

    // Every recorded notification is `<service> offline` with the catalogue body.
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let events = read_json(&golden_dir().join("expected").join(id).join("events.json"));
        for (title, body) in golden_notifications(&events) {
            if case["call"]["op"] == "isOffline" {
                assert_eq!(
                    title,
                    format!("{} offline", case["call"]["type"].as_str().unwrap())
                );
            }
            assert_eq!(body, OFFLINE_BODY, "{id}");
        }
    }

    // The unix prepare_launch replay's Epic inputs: 64 recorded, none of them takes a delta.
    let taking_any: BTreeSet<String> = cases
        .iter()
        .filter(|case| case_deltas(case).iter().any(Option::is_some))
        .map(|case| case["id"].as_str().unwrap().to_string())
        .collect();
    let expected = golden_dir().join("../prepare_launch/expected");
    let mut named = 0;
    for entry in std::fs::read_dir(&expected).unwrap() {
        let input = entry.unwrap().path().join("input.json");
        if !input.is_file() {
            continue;
        }
        if let Some(exchange) = read_json(&input)["epicStatusExchange"].as_str() {
            named += 1;
            assert!(
                !taking_any.contains(exchange),
                "{input:?} names {exchange}, which takes a delta"
            );
        }
    }
    assert_eq!(named, 64);
}

#[test]
fn an_empty_case_list_is_below_the_floor() {
    assert!(check_floor("golden epic_status", 0, EPIC_STATUS_FLOOR).is_err());
    assert!(check_floor("golden epic_status", EPIC_STATUS_FLOOR, EPIC_STATUS_FLOOR).is_ok());
}

#[test]
fn the_status_request_is_one_json_get_and_the_offline_app_makes_none() {
    // Not online: no request, offline, no notification.
    let rig = Rig::new("monitor-offline-nothing-recorded", false);
    assert!(runtime().block_on(epic_service_offline(&rig.ctx, EpicService::default())));
    assert!(rig.ui.events().is_empty());
    rig.replay.finish().unwrap();

    // Online with nothing recorded: the one GET is an unmatched request, which the replay fails and the fetch
    // seam answers as a network failure, so the check is offline (unreachable) with one fixed warning.
    let rig = Rig::new("nothing-recorded", true);
    assert!(runtime().block_on(epic_service_offline(&rig.ctx, EpicService::default())));
    assert!(rig.replay.finish().is_err());
    let lines = rig.log.lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].0, "warn");
    assert!(!lines[0].1.contains("epicgames"));
}

/// The live evidence for D-27 (`recorded/epic_status/live-components-2026-11-28`, a hand-recorded case whose
/// `NOTE.md` names the URL and the fetch date): the three services the launcher asks about are listed, and the
/// check answers by the rule from each one's recorded status. Nothing from the response body is printed.
#[test]
fn live_components_response_lists_the_three_services_and_answers_by_the_rule() {
    const CASE: &str = "live-components-2026-11-28";
    const STATUSES: [&str; 5] = [
        "operational",
        "degraded_performance",
        "partial_outage",
        "major_outage",
        "under_maintenance",
    ];
    let body = read_json(
        &fixtures()
            .join("recorded/epic_status")
            .join(CASE)
            .join("body-1.json"),
    );
    let components = body["components"].as_array().expect("a components list");
    // Every status the live endpoint sent is one of the documented words, and never the literal `major`.
    for component in components {
        let status = component["status"].as_str().expect("a status text");
        assert!(STATUSES.contains(&status), "an undocumented status word");
    }
    for service in [
        EpicService::EpicGamesStore,
        EpicService::Fortnite,
        EpicService::RocketLeague,
    ] {
        let listed: Vec<&str> = components
            .iter()
            .filter(|component| component["name"] == service.name())
            .map(|component| component["status"].as_str().unwrap())
            .collect();
        assert!(!listed.is_empty(), "{} is not listed", service.name());
        // The first listed entry decides, as in the check.
        let status = listed[0];
        let want_offline = status == "major_outage";
        let rig = Rig::new(CASE, true);
        let got = runtime().block_on(epic_service_offline(&rig.ctx, service));
        assert_eq!(
            got,
            want_offline,
            "{} answered by its status",
            service.name()
        );
        // The one recorded GET was made, and an operational service logs and shows nothing.
        rig.replay.finish().unwrap();
        assert_eq!(rig.ui.events().len(), usize::from(want_offline));
        assert_eq!(rig.log.lines().len(), 0);
        if status == "operational" {
            assert!(!got, "{} is operational, so online", service.name());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// golden/check_wine
// ---------------------------------------------------------------------------------------------

fn check_wine_dir() -> PathBuf {
    fixtures().join("golden/check_wine")
}

/// The one ordered record of what a case did that the golden also orders: each in-process call, each dialog
/// and each backend log line, as text.
type Timeline = Arc<std::sync::Mutex<Vec<String>>>;

fn push(timeline: &Timeline, entry: String) {
    timeline
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(entry);
}

/// The backend log, recorded into the timeline as `log:<level>:<text>`.
struct TimelineLog(Timeline);

impl EngineLog for TimelineLog {
    fn info(&self, line: &str) {
        push(&self.0, format!("log:info:{line}"));
    }
    fn warn(&self, line: &str) {
        push(&self.0, format!("log:warn:{line}"));
    }
    fn error(&self, line: &str) {
        push(&self.0, format!("log:error:{line}"));
    }
}

/// The scripted dialog source, recording each question into the timeline as `dialog`.
struct TimelineDialogs {
    inner: Arc<ScriptedDialogs>,
    timeline: Timeline,
}

impl LaunchDialogs for TimelineDialogs {
    fn ask(
        &self,
        title: &str,
        message: &str,
        buttons: &[String],
    ) -> gamelib_core::process::BoxFuture<Option<usize>> {
        push(&self.timeline, "dialog".to_string());
        self.inner.ask(title, message, buttons)
    }
}

/// A context over a fake HOME on one platform, with the recording sinks, the English catalogue and a scripted
/// dialog source. Nothing here opens a socket or spawns a process.
struct CheckRig {
    _home: FakeHome,
    ctx: LaunchCtx,
    ui: Arc<RecordingUi>,
    dialogs: Arc<ScriptedDialogs>,
    timeline: Timeline,
}

impl CheckRig {
    fn new(platform: Platform, answers: Vec<Option<usize>>) -> CheckRig {
        let home = FakeHome::new("launch-check-wine-");
        let root = home.root().to_path_buf();
        let app_folder = root.join(".config").join("GameLib");
        let timeline: Timeline = Arc::default();
        let ui = Arc::new(RecordingUi::new());
        let engine = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                platform,
                EnginePaths {
                    tools_path: app_folder.join("tools"),
                    user_data: app_folder.clone(),
                    app_folder: app_folder.clone(),
                    user_home: root.clone(),
                    temp: root.join("tmp"),
                },
                Shutdown::new(),
            )
            .with_ui(ui.clone())
            .with_log(Arc::new(TimelineLog(timeline.clone())))
            .with_i18n(Arc::new(gamelib_i18n::Catalog::load(&locales_dir(), "en")))
            .with_app_version(ORACLE_VERSION),
        );
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            ORACLE_VERSION,
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), app_folder.join("tools")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: app_folder.clone(),
                user_data: app_folder,
                temp: root.join("tmp"),
                public_dir: None,
            },
            ORACLE_VERSION.to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        let dialogs = Arc::new(ScriptedDialogs::new(answers));
        let ctx =
            LaunchCtx::new(engine, knownfix, wine, info).with_dialogs(Arc::new(TimelineDialogs {
                inner: dialogs.clone(),
                timeline: timeline.clone(),
            }));
        CheckRig {
            _home: home,
            ctx,
            ui,
            dialogs,
            timeline,
        }
    }
}

fn wine_of(value: &Value) -> WineInstallation {
    serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"))
}

fn platform_named(name: &str) -> Platform {
    match name {
        "linux" => Platform::Linux,
        "mac" => Platform::Mac,
        "windows" => Platform::Windows,
        other => panic!("unknown platform {other}"),
    }
}

/// What the case scripted for the dialog: `none` (nothing was asked in the TS), `null` (a dismissal) or the index
/// of the button clicked.
fn scripted_answers(input: &Value) -> Vec<Option<usize>> {
    match &input["scripted"]["dialog"] {
        Value::String(none) if none == "none" => Vec::new(),
        Value::Null => vec![None],
        index => vec![Some(index.as_u64().expect("a button index") as usize)],
    }
}

/// The golden's trace entries that are ordered against each other, as the timeline's text, sorted by `seq`.
fn golden_timeline(dir: &Path) -> Vec<String> {
    let mut entries: Vec<(u64, String)> = Vec::new();
    for request in read_json(&dir.join("requests.json")).as_array().unwrap() {
        entries.push((
            request["seq"].as_u64().unwrap(),
            format!(
                "call:{}:{}",
                request["channel"].as_str().unwrap(),
                request["args"]
            ),
        ));
    }
    for dialog in read_json(&dir.join("dialogs.json")).as_array().unwrap() {
        entries.push((dialog["seq"].as_u64().unwrap(), "dialog".to_string()));
    }
    for event in read_json(&dir.join("events.json")).as_array().unwrap() {
        let level = match event["level"].as_str().unwrap() {
            "warning" => "warn",
            other => other,
        };
        entries.push((
            event["seq"].as_u64().unwrap(),
            format!("log:{level}:{}", event["text"].as_str().unwrap()),
        ));
    }
    entries.sort_by_key(|(seq, _)| *seq);
    entries.into_iter().map(|(_, text)| text).collect()
}

/// The timeline entry of one scripted call, in the golden's vocabulary (`call:<channel>:<args>`).
fn call_entry(call: &Call) -> String {
    let request = call.to_request();
    format!(
        "call:{}:{}",
        request["channel"].as_str().unwrap(),
        request["args"]
    )
}

/// The golden's writes without the TS-only keys (`seq`, and the `store` marker of the global write).
fn golden_writes(dir: &Path) -> Vec<Value> {
    read_json(&dir.join("writes.json"))
        .as_array()
        .unwrap()
        .iter()
        .map(|write| {
            let mut write = write.clone();
            let object = write.as_object_mut().unwrap();
            object.remove("seq");
            object.remove("store");
            write
        })
        .collect()
}

/// Script the deps from one case's `input.json`: the validity of every wine listed, the discovery replies, the stored
/// release list, the install answer, the default wine and the observer that records each call into the timeline.
fn script_deps(deps: &mut ScriptedPrepareDeps<'_>, input: &Value, timeline: &Timeline) {
    let scripted = &input["scripted"];
    let game_wine = wine_of(&input["storedSettings"]["wineVersion"]);
    let default_wine = wine_of(&input["globalSettings"]["wineVersion"]);
    deps.unlisted_wines_valid = false;
    let valid: Vec<&str> = scripted["validWines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut alternatives: Vec<Result<Vec<WineInstallation>, String>> = Vec::new();
    for reply in scripted["alternatives"].as_array().into_iter().flatten() {
        alternatives.push(match reply.get("reject") {
            Some(message) => Err(message.as_str().unwrap().to_string()),
            None => Ok(reply["list"]
                .as_array()
                .unwrap()
                .iter()
                .map(wine_of)
                .collect()),
        });
    }
    let listed: Vec<&WineInstallation> = alternatives
        .iter()
        .flatten()
        .flatten()
        .chain([&game_wine, &default_wine])
        .collect();
    for wine in listed {
        deps.wine_validity
            .insert(wine.name.clone(), valid.contains(&wine.name.as_str()));
    }
    deps.alternatives_replies = alternatives;
    deps.releases_reply = scripted["releases"].clone();
    if let Some(answer) = scripted["install"].as_str() {
        deps.install_reply = answer.to_string();
    }
    deps.default_wine = Some(default_wine);
    let timeline = timeline.clone();
    deps.observer = Some(Box::new(move |call| push(&timeline, call_entry(call))));
}

fn replay_check_wine(case: &Value, used: &mut BTreeSet<&'static str>) -> Result<(), String> {
    let id = case["id"].as_str().unwrap();
    let dir = check_wine_dir().join("expected").join(id);
    let input = read_json(&dir.join("input.json"));
    if is_pre_sonoma_mac(&input) {
        used.insert(SONOMA_DARWIN_23_DELTA);
    }
    let scripted = &input["scripted"];
    let rig = CheckRig::new(
        platform_named(input["platform"].as_str().unwrap()),
        scripted_answers(&input),
    );
    let host = WineHost {
        darwin_release: input["osRelease"].as_str().map(str::to_string),
        ..WineHost::default()
    };
    let game_wine_value = input["storedSettings"]["wineVersion"].clone();
    let app_name = input["gameInfo"]["app_name"].as_str().unwrap().to_string();

    let mut deps = ScriptedPrepareDeps::new(&rig.ctx, &host);
    script_deps(&mut deps, &input, &rig.timeline);

    let want_result = read_json(&dir.join("result.json"));
    let mut got_writes: Vec<Value> = Vec::new();
    let mut got_log = json!([]);
    let got_result = if input["call"] == "download" {
        // `downloadDefaultWine` called directly: the value, and the global write when there is one.
        let value = runtime().block_on(download_default_wine(&rig.ctx, &deps, &host));
        if let Some(wine) = &value {
            got_writes.push(json!({"target": "global", "key": "wineVersion", "value": wine}));
        }
        json!({"value": value})
    } else {
        let args = CheckWineArgs {
            app_name: app_name.clone(),
            runner: RunnerArg(
                Runner::parse(input["gameInfo"]["runner"].as_str().unwrap()).expect("a runner"),
            ),
            wine_version: game_wine_value.clone(),
            verbose_logs: input["storedSettings"]["verboseLogs"] == true,
            disable_logs: input["globalSettings"]["disableLogs"] == true,
        };
        match runtime().block_on(check_wine_before_launch(&rig.ctx, &deps, args, &host)) {
            Ok(reply) => {
                if scripted["alternatives"][0].get("reject").is_some() {
                    used.insert(NO_WINE_FOUND_DELTA);
                }
                let wine_after = reply
                    .wine_version
                    .as_ref()
                    .map_or(game_wine_value.clone(), |wine| json!(wine));
                if let Some(wine) = &reply.global_wine_version {
                    got_writes
                        .push(json!({"target": "global", "key": "wineVersion", "value": wine}));
                }
                if reply.persist_game_wine {
                    got_writes.push(json!({
                        "target": "game", "appName": app_name, "key": "wineVersion", "value": reply.wine_version
                    }));
                }
                got_log = serde_json::to_value(&reply.log).unwrap();
                json!({"ok": reply.ok, "wineVersionAfter": wine_after})
            }
            Err(reason) => json!({"error": reason}),
        }
    };
    if got_result != want_result {
        return Err(format!("{id}: result want {want_result} got {got_result}"));
    }
    if got_writes != golden_writes(&dir) {
        return Err(format!(
            "{id}: writes want {:?} got {got_writes:?}",
            golden_writes(&dir)
        ));
    }
    if got_log
        != read_json(&dir.join("log.json"))
            .as_array()
            .map_or(json!([]), |entries| {
                Value::Array(
                    entries
                        .iter()
                        .map(|e| json!({"level": e["level"], "parts": e["parts"]}))
                        .collect(),
                )
            })
    {
        return Err(format!("{id}: the per-game log differs: got {got_log}"));
    }

    // The dialogs: the question, its answer and that the window was raised before it.
    let want_dialogs = read_json(&dir.join("dialogs.json"));
    let want_dialogs = want_dialogs.as_array().unwrap();
    let asked = rig.dialogs.asked();
    if asked.len() != want_dialogs.len() {
        return Err(format!(
            "{id}: {} dialog(s) recorded, {} asked",
            want_dialogs.len(),
            asked.len()
        ));
    }
    let answers = scripted_answers(&input);
    for (want, got) in want_dialogs.iter().zip(&asked) {
        let same = want["title"] == json!(got.title)
            && want["message"] == json!(got.message)
            && want["buttons"] == json!(got.buttons);
        if !same {
            return Err(format!("{id}: dialog want {want} got {got:?}"));
        }
        let answer = answers.first().copied().flatten();
        let scripted_answer = answer.map_or(Value::Null, |index| json!(index));
        // A dismissal is mapped to the last button, "No" (index 1), exactly as the TS dialog layer mapped it.
        if want["scriptedAnswer"] != scripted_answer
            || want["response"] != json!(answer.unwrap_or(1))
        {
            return Err(format!("{id}: dialog answer want {want}"));
        }
        if want["raisedMainWindow"] != true {
            return Err(format!(
                "{id}: a dialog the TS asked without raising the window"
            ));
        }
    }
    let raised = rig
        .ui
        .events()
        .iter()
        .filter(|event| matches!(event, UiEvent::RaiseMainWindow))
        .count();
    if raised != want_dialogs.len() {
        return Err(format!(
            "{id}: the main window was raised {raised} time(s) for {} dialog(s)",
            want_dialogs.len()
        ));
    }

    // The calls, the dialogs and the backend log lines in the one order the TS made them.
    let want_timeline = golden_timeline(&dir);
    let got_timeline = rig
        .timeline
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if want_timeline != got_timeline {
        return Err(format!(
            "{id}: timeline\n  want {want_timeline:#?}\n  got  {got_timeline:#?}"
        ));
    }
    Ok(())
}

#[test]
fn every_golden_check_wine_case_replays() {
    let cases = read_json(&check_wine_dir().join("cases.json"));
    let cases = cases.as_array().expect("cases.json is an array");
    check_floor("golden check_wine", cases.len(), CHECK_WINE_FLOOR).unwrap();
    let manifest = read_json(&check_wine_dir().join("MANIFEST.json"));
    assert_eq!(
        manifest["count"].as_u64().unwrap() as usize,
        cases.len(),
        "MANIFEST count"
    );
    assert!(
        manifest["floor"].as_u64().unwrap() as usize <= CHECK_WINE_FLOOR,
        "the MANIFEST floor is above the one this file holds"
    );

    let mut failures = Vec::new();
    let mut used = BTreeSet::new();
    let mut compared = 0usize;
    for case in cases {
        let call = case["call"].as_str().unwrap();
        assert!(
            CHECK_WINE_CALLS.contains(&call),
            "{}: a call kind this replay does not handle: {call}",
            case["id"]
        );
        compared += 1;
        if let Err(problem) = replay_check_wine(case, &mut used) {
            failures.push(problem);
        }
    }
    println!("golden check_wine: compared {compared} floor {CHECK_WINE_FLOOR}");
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(compared, cases.len());

    // The delta is documented in the slice, and a delta that no case uses is itself an error.
    let deltas = read_json(&check_wine_dir().join("deltas.json"));
    let documented: BTreeSet<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        documented,
        BTreeSet::from([NO_WINE_FOUND_DELTA, SONOMA_DARWIN_23_DELTA]),
        "deltas.json documents exactly the no-wine-found and Sonoma deltas"
    );
    for key in [NO_WINE_FOUND_DELTA, SONOMA_DARWIN_23_DELTA] {
        assert!(
            deltas[key].as_str().unwrap().len() > 40,
            "{key}: a delta without a reason of its own is not documented"
        );
    }
    assert!(
        deltas[SONOMA_DARWIN_23_DELTA]
            .as_str()
            .unwrap()
            .starts_with("quick 261206-foe:"),
        "the Sonoma delta's reason opens with its quick task"
    );
    assert_eq!(
        used,
        BTreeSet::from([NO_WINE_FOUND_DELTA, SONOMA_DARWIN_23_DELTA])
    );
}

#[test]
fn the_check_wine_sonoma_delta_names_exactly_the_cases_it_changes() {
    let cases = read_json(&check_wine_dir().join("cases.json"));
    let affected: BTreeSet<String> = cases
        .as_array()
        .expect("cases.json is an array")
        .iter()
        .map(|case| case["id"].as_str().unwrap().to_string())
        .filter(|id| {
            let input = read_json(
                &check_wine_dir()
                    .join("expected")
                    .join(id)
                    .join("input.json"),
            );
            is_pre_sonoma_mac(&input)
        })
        .collect();
    let expected: BTreeSet<String> = [
        "download-mac-darwin-14-crossover",
        "download-mac-darwin-22-crossover",
    ]
    .iter()
    .map(|id| id.to_string())
    .collect();
    assert_eq!(affected, expected, "the cases on Darwin 14 to 22");

    let deltas = read_json(&check_wine_dir().join("deltas.json"));
    let reason = deltas[SONOMA_DARWIN_23_DELTA].as_str().unwrap();
    for id in &expected {
        assert!(reason.contains(id.as_str()), "the delta does not name {id}");
        let dir = check_wine_dir().join("expected").join(id);
        // The release list the case scripts holds both types; the install request is what shows the pick.
        let requests = read_json(&dir.join("requests.json"));
        let installs: Vec<&Value> = requests
            .as_array()
            .unwrap()
            .iter()
            .filter(|request| request["channel"] == "wine_manager_install")
            .collect();
        assert_eq!(installs.len(), 1, "{id}: one install request");
        assert_eq!(
            installs[0]["args"][0]["type"], "Wine-Crossover",
            "{id}: the install request must be Wine-Crossover"
        );
        let events = std::fs::read_to_string(dir.join("events.json")).unwrap();
        assert!(
            events.contains("macOS is not Sonoma or higher"),
            "{id}: events.json must log the not-Sonoma line"
        );
    }
}

#[test]
fn an_empty_check_wine_case_list_is_below_the_floor() {
    assert!(check_floor("golden check_wine", 0, CHECK_WINE_FLOOR).is_err());
    assert!(check_floor("golden check_wine", CHECK_WINE_FLOOR, CHECK_WINE_FLOOR).is_ok());
}

#[test]
fn a_context_with_no_dialog_source_answers_every_question_as_a_dismissal() {
    // The CLI has no window: the question is never shown, and the launch is not continued with another wine.
    let rig = CheckRig::new(Platform::Linux, vec![Some(0)]);
    let ctx = LaunchCtx::new(
        rig.ctx.engine.clone(),
        rig.ctx.knownfix.clone(),
        rig.ctx.wine.clone(),
        rig.ctx.info.clone(),
    );
    assert!(ctx.dialogs.is_none());
    let buttons = ["Yes".to_string(), "No".to_string()];
    assert_eq!(
        runtime().block_on(gamelib_launch::prepare::dialogs::ask(
            &ctx, "t", "m", &buttons
        )),
        None
    );
    // And no window was raised for a question nobody saw.
    assert!(rig.ui.events().is_empty());

    let host = WineHost::default();
    let mut deps = ScriptedPrepareDeps::new(&ctx, &host);
    deps.unlisted_wines_valid = false;
    deps.default_wine = Some(wine_of(
        &json!({"name": "Wine-Default-9.0", "type": "wine", "bin": "/d/wine", "wineserver": "/d/wineserver"}),
    ));
    deps.wine_validity
        .insert("Wine-Default-9.0".to_string(), true);
    let args = CheckWineArgs {
        app_name: "app".to_string(),
        runner: RunnerArg(Runner::Gog),
        wine_version: json!({"name": "Wine-Game-8.0", "type": "wine", "bin": "/g/wine"}),
        verbose_logs: false,
        disable_logs: false,
    };
    let reply = runtime()
        .block_on(check_wine_before_launch(&ctx, &deps, args, &host))
        .unwrap();
    assert!(!reply.ok);
    assert!(reply.wine_version.is_none() && !reply.persist_game_wine);
}

#[test]
fn a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on() {
    // The `check-alternatives-empty-download-success` script, with its first (empty) discovery reply replaced by a
    // failure: the check goes on into the default-wine download exactly as for an empty list.
    let dir = check_wine_dir()
        .join("expected")
        .join("check-alternatives-empty-download-success");
    let input = read_json(&dir.join("input.json"));
    let rig = CheckRig::new(Platform::Linux, Vec::new());
    let host = WineHost::default();
    let mut deps = ScriptedPrepareDeps::new(&rig.ctx, &host);
    script_deps(&mut deps, &input, &rig.timeline);
    assert_eq!(deps.alternatives_replies.len(), 2);
    deps.alternatives_replies[0] = Err("discovery-failed".to_string());

    let game_wine_value = input["storedSettings"]["wineVersion"].clone();
    let app_name = input["gameInfo"]["app_name"].as_str().unwrap().to_string();
    let args = CheckWineArgs {
        app_name: app_name.clone(),
        runner: RunnerArg(Runner::parse("legendary").expect("a runner")),
        wine_version: game_wine_value.clone(),
        verbose_logs: false,
        disable_logs: false,
    };
    let reply = runtime()
        .block_on(check_wine_before_launch(&rig.ctx, &deps, args, &host))
        .expect("a failed discovery is no wine found, not a failure");

    let downloaded = wine_of(&json!({
        "name": "Proton-CachyOS-9.0",
        "type": "proton",
        "bin": "/pins/wines/Proton-CachyOS-9.0/proton"
    }));
    assert!(reply.ok);
    assert_eq!(reply.wine_version, Some(downloaded.clone()));
    assert_eq!(reply.global_wine_version, Some(downloaded));
    assert!(reply.persist_game_wine);

    let wine_after = reply
        .wine_version
        .as_ref()
        .map_or(game_wine_value, |wine| json!(wine));
    assert_eq!(
        json!({"ok": reply.ok, "wineVersionAfter": wine_after}),
        read_json(&dir.join("result.json"))
    );
    let mut writes: Vec<Value> = Vec::new();
    if let Some(wine) = &reply.global_wine_version {
        writes.push(json!({"target": "global", "key": "wineVersion", "value": wine}));
    }
    if reply.persist_game_wine {
        writes.push(json!({
            "target": "game", "appName": app_name, "key": "wineVersion", "value": reply.wine_version
        }));
    }
    assert_eq!(writes, golden_writes(&dir));
    assert!(rig.dialogs.asked().is_empty());

    let timeline = rig
        .timeline
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let line =
        "log:error:Error when looking for an alternative wine version Error: discovery-failed";
    assert_eq!(timeline.iter().filter(|entry| *entry == line).count(), 1);
    let first_discovery = timeline
        .iter()
        .position(|entry| entry == "call:wine_discover_alternatives:[true]")
        .expect("the check asked for the alternative wines");
    assert_eq!(timeline[first_discovery + 1], line);
}

/// A context over the rig's parts whose dialog source is asked and never answers (a user who has not clicked yet),
/// and the question's recorder.
fn unanswered_context(rig: &CheckRig) -> (LaunchCtx, Arc<UnansweredDialogs>) {
    let dialogs = Arc::new(UnansweredDialogs::default());
    let ctx = LaunchCtx::new(
        rig.ctx.engine.clone(),
        rig.ctx.knownfix.clone(),
        rig.ctx.wine.clone(),
        rig.ctx.info.clone(),
    )
    .with_dialogs(dialogs.clone());
    (ctx, dialogs)
}

/// The inputs that reach the use-another-wine question: the game's wine is not valid and the default one is.
fn wine_change_question_inputs<'a>(
    ctx: &'a LaunchCtx,
    host: &'a WineHost,
) -> (ScriptedPrepareDeps<'a>, CheckWineArgs) {
    let mut deps = ScriptedPrepareDeps::new(ctx, host);
    deps.unlisted_wines_valid = false;
    deps.default_wine = Some(wine_of(
        &json!({"name": "Wine-Default-9.0", "type": "wine", "bin": "/d/wine", "wineserver": "/d/wineserver"}),
    ));
    deps.wine_validity
        .insert("Wine-Default-9.0".to_string(), true);
    let args = CheckWineArgs {
        app_name: "app".to_string(),
        runner: RunnerArg(Runner::Gog),
        wine_version: json!({"name": "Wine-Game-8.0", "type": "wine", "bin": "/g/wine"}),
        verbose_logs: false,
        disable_logs: false,
    };
    (deps, args)
}

/// Yields until the dialog has been asked once, then begins the shutdown (cancels the token).
async fn cancel_once_asked(dialogs: &UnansweredDialogs, token: CancellationToken) {
    while dialogs.asked().len() != 1 {
        tokio::task::yield_now().await;
    }
    token.cancel();
}

#[test]
fn a_shutdown_while_the_wine_change_question_is_open_ends_the_op_and_releases_the_launch_registrant(
) {
    // The defect (88.1-REVIEW WR-04): the question parked the op's thread, so nothing polled the `select!` that
    // races the shutdown token, and the `launch` registrant was held through the whole drain budget.
    let rig = CheckRig::new(Platform::Linux, Vec::new());
    let (ctx, dialogs) = unanswered_context(&rig);
    let host = WineHost::default();
    let (deps, args) = wine_change_question_inputs(&ctx, &host);
    let token = ctx.engine.shutdown.token();

    let (answer, ()) = runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(
                gamelib_launch::guarded("launch_check_wine_before_launch", &ctx, async {
                    check_wine_before_launch(&ctx, &deps, args, &host)
                        .await
                        .map_err(str::to_string)
                        .and_then(|reply| serde_json::to_value(&reply).map_err(|e| e.to_string()))
                }),
                cancel_once_asked(&dialogs, token),
            )
        })
        .await
        .expect("the op did not end within 10 s of the shutdown")
    });

    assert_eq!(
        answer,
        Err("launch_check_wine_before_launch:shutdown".to_string())
    );
    assert!(
        ctx.engine
            .shutdown
            .drain(Duration::from_millis(50))
            .is_empty(),
        "a registrant is still held after the op ended"
    );
    let asked = dialogs.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].title, "Wine not found!");
}

#[test]
fn a_shutdown_while_the_wine_change_question_is_open_is_a_no_and_the_launch_is_not_continued() {
    // The todo's second half: the question itself watches the token, so a shutdown is a dismissal, which is "No".
    let rig = CheckRig::new(Platform::Linux, Vec::new());
    let (ctx, dialogs) = unanswered_context(&rig);
    let host = WineHost::default();
    let (deps, args) = wine_change_question_inputs(&ctx, &host);
    let token = ctx.engine.shutdown.token();

    let (reply, ()) = runtime().block_on(async {
        tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(
                check_wine_before_launch(&ctx, &deps, args, &host),
                cancel_once_asked(&dialogs, token),
            )
        })
        .await
        .expect("the question did not end within 10 s of the shutdown")
    });

    let reply = reply.unwrap();
    assert!(!reply.ok);
    assert!(reply.wine_version.is_none() && !reply.persist_game_wine);
    assert_eq!(dialogs.asked().len(), 1);
    let timeline = rig.timeline.lock().unwrap_or_else(|e| e.into_inner());
    assert!(
        timeline.contains(&"log:info:User canceled the launch".to_string()),
        "{timeline:?}"
    );
}

#[test]
fn once_shutdown_has_begun_no_question_is_shown_and_no_window_is_raised() {
    let rig = CheckRig::new(Platform::Linux, vec![Some(0)]);
    rig.ctx.engine.shutdown.token().cancel();
    let buttons = ["Yes".to_string(), "No".to_string()];
    let answer = runtime().block_on(gamelib_launch::prepare::dialogs::ask(
        &rig.ctx, "t", "m", &buttons,
    ));
    assert_eq!(answer, None);
    // The scripted Yes was never consumed, and nothing reached the dialog or the window.
    assert!(rig.dialogs.asked().is_empty());
    assert!(!rig.ui.events().contains(&UiEvent::RaiseMainWindow));
    let timeline = rig.timeline.lock().unwrap_or_else(|e| e.into_inner());
    assert!(!timeline.contains(&"dialog".to_string()), "{timeline:?}");
}

#[test]
fn the_wine_change_question_shows_wine_names_as_written() {
    // The question is a native message box (rfd), which shows text as given: wine names holding ' / & < > are
    // placed as written, not HTML-escaped (quick 261204-bjt).
    let rig = CheckRig::new(Platform::Linux, vec![Some(1)]);
    let host = WineHost::default();
    let mut deps = ScriptedPrepareDeps::new(&rig.ctx, &host);
    deps.unlisted_wines_valid = false;
    deps.default_wine = Some(wine_of(&json!({
        "name": "Proton's 9.0 / AT&T <beta>",
        "type": "wine",
        "bin": "/d/wine",
        "wineserver": "/d/wineserver"
    })));
    deps.wine_validity
        .insert("Proton's 9.0 / AT&T <beta>".to_string(), true);
    let args = CheckWineArgs {
        app_name: "app".to_string(),
        runner: RunnerArg(Runner::Gog),
        wine_version: json!({"name": "Wine-GE's 8.0 / x64", "type": "wine", "bin": "/g/wine"}),
        verbose_logs: false,
        disable_logs: false,
    };
    let reply = runtime()
        .block_on(check_wine_before_launch(&rig.ctx, &deps, args, &host))
        .unwrap();
    assert!(!reply.ok);

    let asked = rig.dialogs.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let question = &asked[0];
    assert_eq!(question.title, "Wine not found!");
    assert_eq!(
        question.message,
        "We could not find the selected wine version to launch this title (Wine-GE's 8.0 / x64). \n \
         We found another one, do you want to continue launching using Proton's 9.0 / AT&T <beta> ?"
    );
    // The en catalogue labels the buttons `YES` and `NO` (the check_wine goldens record the same).
    assert_eq!(question.buttons, vec!["YES".to_string(), "NO".to_string()]);
}
