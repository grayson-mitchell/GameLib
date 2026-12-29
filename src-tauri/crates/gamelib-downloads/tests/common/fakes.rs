//! The download manager's ports, scripted from one golden case.
//!
//! Every fake records what it is asked to do into one shared [`Recorder`], in the JSON shape the TS
//! oracle's harness recorded effects in, so a replay compares the two lists directly. Answers come
//! from the case's `input`: whether the app is online, the `rust` answers, the `games`, the
//! `controllers` with a registered abort and the fixture `files`. A runner call blocks until a
//! `settle` step ends it.
//!
//! [`Scenario`] puts the assembled actor over those fakes and a real store row, and
//! [`replay_scenario`] holds it to a golden recorded through the whole TS queue.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::helper_output::FailCause;
use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::actor::spawn_actor;
use gamelib_downloads::element;
use gamelib_downloads::handle::{Command, DownloadsHandle, QueueState};
use gamelib_downloads::ports::{
    BoxFuture, CancelDelete, Clock, Dialog, DownloadsCtx, Emitter, Host, RunError, RunOutcome,
    Runner,
};
use gamelib_downloads::store::{DownloadStore, StoreWrite, ROW_KEY};
use gamelib_i18n::Catalog;
use gamelib_log::{Level, Prefix};
use gamelib_store::atomic::write_atomic;
use gamelib_store::host::{Store, StoreHost, Writer};
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use serde_json::{json, Map, Value};
use tokio::sync::oneshot;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// The oracle harness's `PINNED_NOW_MS`: 2026-12-17T12:00:00Z.
pub const PINNED_NOW_MS: u64 = 1_797_508_800_000;

/// What one scenario did since the last [`Recorder::take`].
#[derive(Clone)]
pub struct Recorder {
    start: Instant,
    effects: Arc<Mutex<Vec<Value>>>,
}

impl Recorder {
    fn new() -> Recorder {
        Recorder {
            start: Instant::now(),
            effects: Arc::default(),
        }
    }

    pub fn now_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub fn record(&self, mut effect: Value) {
        effect["atMs"] = json!(self.now_ms());
        self.effects.lock().unwrap().push(effect);
    }

    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.effects.lock().unwrap())
    }
}

struct PendingRun {
    op: &'static str,
    runner: String,
    app: String,
    cancel: CancellationToken,
    answer: oneshot::Sender<RunOutcome>,
}

/// Records each call, and answers an `install` or `update` when [`FakeRunner::settle`] does.
pub struct FakeRunner {
    recorder: Recorder,
    controllers: Vec<String>,
    pending: Mutex<Vec<PendingRun>>,
    abort_on_cancel: AtomicBool,
    /// The apps another operation holds.
    busy: Mutex<BTreeSet<String>>,
}

/// The argument object the TS built for the runner call, read back out of the element the port was
/// handed: the listed params that are present, under the TS argument names.
fn call_args(element: &Json, fields: &[(&str, &str)]) -> Value {
    let params = element.to_value()["params"].clone();
    let mut args = Map::new();
    for (param, arg) in fields {
        if let Some(value) = params.get(param) {
            args.insert((*arg).to_owned(), value.clone());
        }
    }
    Value::Object(args)
}

const INSTALL_ARGS: &[(&str, &str)] = &[
    ("path", "path"),
    ("installDlcs", "installDlcs"),
    ("sdlList", "sdlList"),
    ("platformToInstall", "platformToInstall"),
    ("installLanguage", "installLanguage"),
    ("build", "build"),
    ("branch", "branch"),
    ("steamForceWindowsViaBottle", "steamForceWindowsViaBottle"),
    ("steamOptInDlc", "steamOptInDlc"),
];

const UPDATE_ARGS: &[(&str, &str)] = &[
    ("build", "build"),
    ("branch", "branch"),
    ("installLanguage", "language"),
    ("installDlcs", "dlcs"),
    ("dependencies", "dependencies"),
    ("unattended", "unattended"),
    ("steamOptInDlc", "steamOptInDlc"),
];

impl FakeRunner {
    fn call(
        &self,
        op: &'static str,
        element: &Json,
        args: Value,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        let app = element::app_name(element).unwrap().to_owned();
        let runner = element::runner(element).unwrap().to_owned();
        self.recorder.record(json!({
            "kind": "runner", "op": op, "runner": runner, "appName": app, "args": [args]
        }));
        let (answer, answered) = oneshot::channel();
        let aborted = cancel.clone();
        let abort_on_cancel = self.abort_on_cancel.load(Ordering::SeqCst);
        self.pending.lock().unwrap().push(PendingRun {
            op,
            runner,
            app,
            cancel,
            answer,
        });
        Box::pin(async move {
            let answered = async {
                match answered.await {
                    Ok(outcome) => outcome,
                    Err(_) => std::future::pending().await,
                }
            };
            tokio::select! {
                () = aborted.cancelled(), if abort_on_cancel => {
                    RunOutcome::of(element::DmStatus::Abort)
                }
                outcome = answered => outcome,
            }
        })
    }

    /// Makes every call from now on answer `abort` by itself as soon as its token is cancelled.
    pub fn abort_on_cancel(&self) {
        self.abort_on_cancel.store(true, Ordering::SeqCst);
    }

    /// Makes the runner report that another operation holds `app`.
    pub fn set_busy(&self, app: &str) {
        self.busy.lock().unwrap().insert(app.to_owned());
    }

    /// Ends the oldest pending call for `app` with a golden `settle` step's `result`.
    pub fn settle(&self, app: &str, result: &Value) {
        let call = {
            let mut pending = self.pending.lock().unwrap();
            let index = pending
                .iter()
                .position(|call| call.app == app)
                .unwrap_or_else(|| panic!("no pending runner call to settle: {app}"));
            pending.remove(index)
        };
        call.answer
            .send(outcome_of(result))
            .unwrap_or_else(|_| panic!("nobody awaits the runner call for {app}"));
    }

    /// The cancel token the oldest pending call for `app` was handed.
    pub fn cancel_token(&self, app: &str) -> CancellationToken {
        let pending = self.pending.lock().unwrap();
        let call = pending.iter().find(|call| call.app == app);
        call.unwrap().cancel.clone()
    }

    /// The calls no `settle` ended, as the golden's `pending` spells them.
    pub fn pending(&self) -> Vec<String> {
        let pending = self.pending.lock().unwrap();
        pending
            .iter()
            .map(|call| format!("{}:{}:{}", call.op, call.runner, call.app))
            .collect()
    }

    /// Whether every pending call still has its future alive to receive an answer.
    pub fn every_pending_call_is_awaited(&self) -> bool {
        let pending = self.pending.lock().unwrap();
        pending.iter().all(|call| !call.answer.is_closed())
    }
}

/// A golden `settle` result as the port's outcome. A TS resolution maps field for field. The port
/// has no rejection, so a scripted one is the error outcome its adapter would answer, with the
/// reason the TS rendered for it (`${error}`, so `Error: <message>`).
pub fn outcome_of(result: &Value) -> RunOutcome {
    if let Some(reject) = result.get("reject") {
        return RunOutcome {
            error: Some(RunError {
                message: format!("Error: {}", reject["message"].as_str().unwrap()),
                action: None,
                timed_out: reject["isTimeout"] == json!(true),
                busy: false,
                cause: None,
            }),
            ..RunOutcome::of(element::DmStatus::Error)
        };
    }
    let resolve = &result["resolve"];
    if resolve.get("status").is_none() {
        return RunOutcome::unreported();
    }
    let text = |key: &str| resolve.get(key).and_then(Value::as_str);
    let busy = resolve["busy"] == json!(true);
    let cause = text("cause").and_then(FailCause::parse);
    let failed = text("error").is_some() || text("errorAction").is_some();
    let error = (failed || busy || cause.is_some()).then(|| RunError {
        message: text("error").unwrap_or_default().to_owned(),
        action: text("errorAction").map(str::to_owned),
        timed_out: false,
        busy,
        cause,
    });
    RunOutcome {
        status: element::DmStatus::parse(text("status").unwrap()).unwrap(),
        deferred_to_setup: resolve["deferredToSetup"] == json!(true),
        handed_off_to_steam: resolve["handedOffToSteam"] == json!(true),
        error,
        unreported: false,
        unconfirmed: resolve["unconfirmed"] == json!(true),
    }
}

impl Runner for FakeRunner {
    fn install(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        let args = call_args(&element, INSTALL_ARGS);
        self.call("install", &element, args, cancel)
    }

    fn update(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        let args = call_args(&element, UPDATE_ARGS);
        self.call("update", &element, args, cancel)
    }

    fn abortable(&self, element: &Json) -> bool {
        let app = element::app_name(element).unwrap();
        self.controllers.iter().any(|id| id == app)
    }

    fn abort(&self, element: &Json) -> bool {
        self.recorder
            .record(json!({ "kind": "abort", "appName": element::app_name(element).unwrap() }));
        self.abortable(element)
    }

    // Records nothing: a golden replay holds every effect of the recording.
    fn busy(&self, element: &Json) -> bool {
        let app = element::app_name(element).unwrap();
        self.busy.lock().unwrap().contains(app)
    }

    fn stop(&self, element: &Json) {
        self.recorder.record(json!({
            "kind": "runner",
            "op": "stop",
            "runner": element::runner(element).unwrap(),
            "appName": element::app_name(element).unwrap(),
            "args": [false],
        }));
    }
}

/// Records notifications, dialogs, log lines and the requests the TS made over its Rust channel.
pub struct FakeHost {
    recorder: Recorder,
    online: AtomicBool,
    /// Per channel, the scripted answers in order; the last one repeats.
    rust: Mutex<HashMap<String, VecDeque<Value>>>,
    games: Map<String, Value>,
    home: tempfile::TempDir,
    hold: Mutex<Option<Hold>>,
    head_check: Mutex<Option<oneshot::Receiver<()>>>,
    size_lookup: Mutex<Option<oneshot::Receiver<()>>>,
}

/// One armed [`FakeHost::hold_at_log`].
struct Hold {
    text: String,
    entered: std::sync::mpsc::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}

/// The test's end of a [`FakeHost::hold_at_log`]. Dropping it releases the held thread.
pub struct Held {
    entered: std::sync::mpsc::Receiver<()>,
    _release: std::sync::mpsc::Sender<()>,
}

impl Held {
    /// Blocks until the log line has been reached, and so until the logging task is held.
    pub fn wait(&self) {
        self.entered
            .recv_timeout(Duration::from_secs(10))
            .expect("the held log line was never reached");
    }
}

impl FakeHost {
    /// Holds whoever next logs `text` inside that call, until the answer is dropped. The actor logs
    /// from its loop, so this keeps it from receiving anything. It blocks a thread: only for a test
    /// on a multi-thread runtime.
    pub fn hold_at_log(&self, text: &str) -> Held {
        let (entered_tx, entered) = std::sync::mpsc::channel();
        let (release_tx, release) = std::sync::mpsc::channel();
        *self.hold.lock().unwrap() = Some(Hold {
            text: text.to_owned(),
            entered: entered_tx,
            release,
        });
        Held {
            entered,
            _release: release_tx,
        }
    }

    /// Makes the next check of a Steam head answer only once the returned sender is used or dropped.
    pub fn hold_head_check(&self) -> oneshot::Sender<()> {
        let (release, held) = oneshot::channel();
        *self.head_check.lock().unwrap() = Some(held);
        release
    }

    /// Makes the next size lookup answer only once the returned sender is used or dropped.
    pub fn hold_size_lookup(&self) -> oneshot::Sender<()> {
        let (release, held) = oneshot::channel();
        *self.size_lookup.lock().unwrap() = Some(held);
        release
    }

    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
    }

    fn game(&self, runner: &str, app_name: &str) -> Value {
        let key = format!("{runner}:{app_name}");
        self.games.get(&key).cloned().unwrap_or_default()
    }

    /// The shell's Steam size lookup, as far as a recording shows it.
    fn steam_size_text(&self, element: &Json) -> String {
        let info = element.to_value()["params"]["gameInfo"].clone();
        if info["is_installed"] == json!(true) {
            if let Some(size) = info["install"]["install_size"].as_str() {
                return size.to_owned();
            }
        }
        let app = element::app_name(element).unwrap();
        let warn = |text: &str| log_as(&self.recorder, Level::Warning, "Steam", text);
        if app.is_empty() || !app.bytes().all(|byte| byte.is_ascii_digit()) {
            warn("getSteamInstallSize: rejected an appId that is not a numeric string (T-06-01)");
            return "?? MB".to_owned();
        }
        let channel = "steamcm_store_appdetails";
        log_as(
            &self.recorder,
            Level::Debug,
            "Steam",
            &format!("[steamcm] rust {channel}"),
        );
        self.recorder
            .record(json!({ "kind": "rust", "channel": channel, "args": [{ "appId": app }] }));
        let answer = self.answer(
            channel,
            json!({ "resolve": { "ok": false, "kind": "unavailable" } }),
        );
        let failed = format!("getSteamInstallSize: store appdetails failed for appId {app}:");
        if let Some(reason) = answer["reject"].as_str() {
            warn(&format!("{failed} Error: {reason}"));
        } else if answer["resolve"]["ok"] != json!(true) {
            warn(&format!(
                "{failed} {}",
                answer["resolve"]["kind"].as_str().unwrap()
            ));
        } else if let Some(bytes) = answer["resolve"]["result"]["storageBytes"]
            .as_u64()
            .filter(|bytes| *bytes > 0)
        {
            return file_size(bytes);
        }
        "?? MB".to_owned()
    }

    fn answer(&self, channel: &str, default: Value) -> Value {
        let mut rust = self.rust.lock().unwrap();
        match rust.get_mut(channel) {
            Some(answers) if answers.len() > 1 => answers.pop_front().unwrap(),
            Some(answers) => answers.front().cloned().unwrap(),
            None => default,
        }
    }
}

/// The TS `getFileSize`, for the sizes the recordings hold.
fn file_size(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < units.len() {
        size /= 1024.0;
        unit += 1;
    }
    format!("{} {}", (size * 100.0).round() / 100.0, units[unit])
}

impl Host for FakeHost {
    fn online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }

    fn epic_outage(&self) -> BoxFuture<bool> {
        self.recorder.record(json!({
            "kind": "rust", "channel": "launch_epic_service_offline", "args": [null]
        }));
        let answer = self.answer("launch_epic_service_offline", json!({ "resolve": false }));
        // A request answers on a later turn, as the TS one did.
        Box::pin(async move {
            tokio::task::yield_now().await;
            answer["resolve"] == json!(true)
        })
    }

    fn fetch_known_fixes(&self, app_name: &str, runner: &str) {
        self.recorder.record(json!({
            "kind": "rust",
            "channel": "knownfix_fetch_remote",
            "args": [{ "appName": app_name, "runner": runner }],
        }));
        let answer = self.answer("knownfix_fetch_remote", json!({ "resolve": null }));
        if let Some(reason) = answer["reject"].as_str() {
            // Fire and forget: the failure is logged by a later turn, after the run has started.
            let line = format!("Known fixes fetch failed for {app_name}: Error: {reason}");
            let recorder = self.recorder.clone();
            tokio::spawn(async move { record_log(&recorder, Level::Warning, &line) });
        }
    }

    fn remove_gog_manifest(&self, app_name: &str) {
        let manifest = self
            .home
            .path()
            .join("appFolder/gogdlConfig/heroic_gogdl/manifests")
            .join(app_name);
        if manifest.exists() {
            std::fs::remove_file(manifest).unwrap();
        }
    }

    fn size_text(&self, element: Json) -> BoxFuture<Result<String, String>> {
        let text = if element::size_from_steam_store(&element) {
            self.steam_size_text(&element)
        } else {
            let params = element.to_value()["params"].clone();
            let mut options = Map::new();
            for key in ["branch", "build"] {
                if let Some(value) = params.get(key) {
                    options.insert(key.to_owned(), value.clone());
                }
            }
            let app = element::app_name(&element).unwrap();
            let runner = element::runner(&element).unwrap();
            self.recorder.record(json!({
                "kind": "runner", "op": "getInstallInfo", "runner": runner, "appName": app,
                "args": [params["platformToInstall"], options],
            }));
            let info = self.game(runner, app);
            match info["installInfo"]["manifest"]["download_size"].as_u64() {
                Some(bytes) if bytes > 0 => file_size(bytes),
                _ => "?? MB".to_owned(),
            }
        };
        let held = self.size_lookup.lock().unwrap().take();
        Box::pin(async move {
            if let Some(held) = held {
                let _ = held.await;
            }
            Ok(text)
        })
    }

    fn gog_redist_element(&self, element: Json) -> BoxFuture<Result<Option<Json>, String>> {
        let app = element::app_name(&element).unwrap();
        let manifest = self.game("gog", app)["installInfo"]["manifest"].clone();
        let windows =
            element::platform(&element).is_some_and(|p| p.eq_ignore_ascii_case("windows"));
        let mut redist = None;
        let mut failed = None;
        if let (true, Some(dependencies)) = (windows, manifest.get("dependencies")) {
            let channel = "gog_redist_queue_element";
            let mut info = json!({
                "app_name": "gog-redist", "title": "Title of gog-redist",
                "is_installed": false, "install": {},
            });
            if let Some(scripted) = self.game("gog", "gog-redist")["info"].as_object() {
                for (key, value) in scripted {
                    info[key] = value.clone();
                }
            }
            self.recorder.record(
                json!({ "kind": "rust", "channel": channel, "args": [{ "gameInfo": info }] }),
            );
            let answer = self.answer(channel, Value::Null);
            if let Some(reason) = answer["reject"]["message"].as_str() {
                failed = Some(reason.to_owned());
            } else {
                let mut built = answer["resolve"].clone();
                built["params"]["dependencies"] = dependencies.clone();
                redist = Some(Json::from(built));
            }
        }
        Box::pin(async move {
            match failed {
                Some(reason) => Err(reason),
                None => Ok(redist),
            }
        })
    }

    fn steam_head_installed(&self, element: Json) -> BoxFuture<bool> {
        let channel = "steaminstall_queue_head_installed";
        self.recorder.record(json!({
            "kind": "rust",
            "channel": channel,
            "args": [{
                "appId": element::app_name(&element).unwrap(),
                "params": element.to_value()["params"],
            }],
        }));
        let answer = self.answer(channel, json!({ "resolve": false }));
        let held = self.head_check.lock().unwrap().take();
        Box::pin(async move {
            if let Some(held) = held {
                let _ = held.await;
            }
            answer["resolve"] == json!(true)
        })
    }

    /// A Steam delete is a request, recorded with its app id only (what it is allowed to touch is
    /// the shell adapter's business). Any other delete removes the game's folder in the fake home.
    fn cancel_delete(&self, element: Json) -> BoxFuture<CancelDelete> {
        let app = element::app_name(&element).unwrap();
        let runner = element::runner(&element).unwrap();
        let mut outcome = CancelDelete::Done;
        if runner == "steam" {
            let channel = "steaminstall_delete_cancelled";
            self.recorder
                .record(json!({ "kind": "rust", "channel": channel, "args": [{ "appId": app }] }));
            let answer = self.answer(channel, Value::Null);
            if answer["resolve"]["status"] == json!("refused") {
                outcome = match answer["resolve"]["reason"].as_str() {
                    Some("no resumable partial install recorded") => CancelDelete::NothingToDelete,
                    _ => CancelDelete::Refused,
                };
            } else if answer["resolve"]["keptSharedDirectory"] == json!(true) {
                outcome = CancelDelete::KeptSharedDirectory;
            }
        } else if let Some(folder) = self.game(runner, app)["info"]["folder_name"].as_str() {
            let path = element::install_path(&element).unwrap();
            let relative = path.strip_prefix("{home}/").unwrap();
            std::fs::remove_dir_all(self.home.path().join(relative).join(folder)).unwrap();
        }
        Box::pin(async move { outcome })
    }

    fn game_title(&self, runner: &str, app_name: &str) -> Option<String> {
        let scripted = self
            .games
            .get(&format!("{runner}:{app_name}"))
            .and_then(|game| game["info"].get("title"));
        match scripted {
            Some(title) => title.as_str().map(str::to_owned),
            None => Some(format!("Title of {app_name}")),
        }
    }

    fn notify(&self, title: &str, body: &str) {
        self.recorder
            .record(json!({ "kind": "notify", "title": title, "body": body }));
    }

    fn dialog(&self, dialog: Dialog) {
        // The shell raises the window for every error dialog, as the TS did.
        self.recorder.record(json!({ "kind": "raiseWindow" }));
        let buttons = if dialog.buttons.is_empty() {
            Value::Null
        } else {
            let buttons = dialog.buttons.iter();
            Value::Array(
                buttons
                    .map(|button| match &button.action {
                        Some(action) => json!({ "text": button.text, "action": action }),
                        None => json!({ "text": button.text }),
                    })
                    .collect(),
            )
        };
        self.recorder.record(json!({
            "kind": "dialog", "args": [dialog.title, dialog.message, "ERROR", buttons, null]
        }));
    }

    fn log(&self, level: Level, message: &str) {
        record_log(&self.recorder, level, message);
        let hold = {
            let mut armed = self.hold.lock().unwrap();
            match &*armed {
                Some(hold) if hold.text == message => armed.take(),
                _ => None,
            }
        };
        if let Some(hold) = hold {
            let _ = hold.entered.send(());
            // A task woken from this one can sit in this worker's own slot, which no other worker
            // takes from, so holding the thread would hold that task too. This hands them on.
            let _ =
                tokio::task::block_in_place(|| hold.release.recv_timeout(Duration::from_secs(10)));
        }
    }
}

fn record_log(recorder: &Recorder, level: Level, message: &str) {
    log_as(recorder, level, Prefix::DownloadManager.as_str(), message);
}

fn log_as(recorder: &Recorder, level: Level, prefix: &str, message: &str) {
    recorder.record(json!({
        "kind": "log",
        "level": level.as_str(),
        "prefix": prefix,
        "text": message,
    }));
}

/// Records each send as the TS recorded it: a status goes to the renderer and to the app's event
/// listeners, so it is two effects.
pub struct FakeEmitter {
    recorder: Recorder,
}

impl Emitter for FakeEmitter {
    fn queue_changed(&self, elements: &[Json], _finished: &[Json], state: QueueState) {
        let elements: Vec<Value> = elements.iter().map(Json::to_value).collect();
        self.recorder.record(json!({
            "kind": "emit",
            "channel": "changedDMQueueInformation",
            "args": [elements, state.as_str()],
        }));
    }

    fn game_status(&self, payload: Json) {
        let payload = payload.to_value();
        for kind in ["emit", "event"] {
            self.recorder.record(json!({
                "kind": kind, "channel": "gameStatusUpdate", "args": [payload.clone()]
            }));
        }
    }
}

/// The pinned wall clock, moving with tokio's paused clock.
pub struct FakeClock {
    recorder: Recorder,
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        PINNED_NOW_MS + self.recorder.now_ms()
    }
}

/// The fakes of one case, and the [`DownloadsCtx`] over them.
pub struct Fakes {
    pub recorder: Recorder,
    pub runner: Arc<FakeRunner>,
    pub host: Arc<FakeHost>,
    pub ctx: DownloadsCtx,
    /// While set, every write of the store fails and leaves its file as it was.
    pub store_fails: Arc<AtomicBool>,
    /// The case's fixture files that are still on disk, relative to the fake home.
    watched: BTreeSet<String>,
}

impl Fakes {
    /// The fakes for a golden's `input`. Call it on the runtime, so time starts at the test's clock.
    pub fn for_input(input: &Value) -> Fakes {
        let recorder = Recorder::new();
        let home = tempfile::tempdir().unwrap();
        let mut watched = BTreeSet::new();
        for file in input["files"].as_array().into_iter().flatten() {
            let relative = file.as_str().unwrap().to_owned();
            let path = home.path().join(&relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "fixture").unwrap();
            watched.insert(relative);
        }
        let mut rust = HashMap::new();
        if let Some(scripted) = input["rust"].as_object() {
            for (channel, answers) in scripted {
                let answers = answers.as_array().unwrap().iter().cloned().collect();
                rust.insert(channel.clone(), answers);
            }
        }
        let controllers = input["controllers"].as_array().into_iter().flatten();
        let runner = Arc::new(FakeRunner {
            recorder: recorder.clone(),
            controllers: controllers
                .map(|app| app.as_str().unwrap().to_owned())
                .collect(),
            pending: Mutex::default(),
            abort_on_cancel: AtomicBool::new(false),
            busy: Mutex::default(),
        });
        let host = Arc::new(FakeHost {
            recorder: recorder.clone(),
            online: AtomicBool::new(input["online"].as_bool().unwrap_or(true)),
            rust: Mutex::new(rust),
            games: input["games"].as_object().cloned().unwrap_or_default(),
            home,
            hold: Mutex::default(),
            head_check: Mutex::default(),
            size_lookup: Mutex::default(),
        });
        let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
        let ctx = DownloadsCtx {
            runner: runner.clone(),
            host: host.clone(),
            emitter: Arc::new(FakeEmitter {
                recorder: recorder.clone(),
            }),
            clock: Arc::new(FakeClock {
                recorder: recorder.clone(),
            }),
            catalog: {
                let catalog = Arc::new(Catalog::load(&locales, "en"));
                Arc::new(move || Arc::clone(&catalog))
            },
            shutdown: Shutdown::new(),
        };
        Fakes {
            recorder,
            runner,
            host,
            ctx,
            store_fails: Arc::default(),
            watched,
        }
    }

    /// Records a `fileRemoved` for each fixture file that is gone now. The harness looked at the end
    /// of every step, so a replay does too.
    pub fn record_removed_files(&mut self) {
        let home = self.host.home.path().to_owned();
        let recorder = self.recorder.clone();
        self.watched.retain(|relative| {
            let there = home.join(relative).exists();
            if !there {
                recorder.record(json!({
                    "kind": "fileRemoved", "path": format!("{{home}}/{relative}")
                }));
            }
            there
        });
    }
}

/// Lets every task run until it is parked again. The paused clock does not move.
pub async fn park() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

/// The assembled download queue over one case's fakes and a real `store/download-manager` row in a
/// tempdir. Every store write is recorded among the other effects.
pub struct Scenario {
    pub fakes: Fakes,
    pub handle: DownloadsHandle,
    /// The open row the actor writes, for a test that writes it as the renderer does.
    pub store: Arc<Store>,
    dir: tempfile::TempDir,
}

impl Scenario {
    /// Writes the input's `seed` (none for `null`) and boots the queue over it.
    pub fn new(input: &Value) -> Scenario {
        let fakes = Fakes::for_input(input);
        let dir = tempfile::tempdir().unwrap();
        let mut seed = input["seed"].clone();
        if let Some(document) = seed.as_object_mut() {
            // Stamped as already migrated. The recordings are of the queue over its seed as
            // written, and `gamelib-store` would otherwise migrate the file as it opens it.
            document.insert(
                "__internal__".to_owned(),
                json!({ "gamelib": { "schemaVersion": 3 } }),
            );
            std::fs::write(store_path(&dir), seed.to_string()).unwrap();
        }
        let (handle, store) = boot(&fakes, &dir);
        Scenario {
            fakes,
            handle,
            store,
            dir,
        }
    }

    /// A new process over the same store file.
    pub fn restart(&mut self) {
        (self.handle, self.store) = boot(&self.fakes, &self.dir);
    }

    /// The store document on disk, or `null` when there is no file.
    pub fn file(&self) -> Value {
        let path = store_path(&self.dir);
        if path.exists() {
            super::read_json(&path)
        } else {
            Value::Null
        }
    }

    /// Sends `command` without waiting, so the commands of a burst are all queued before the actor
    /// takes the first.
    pub fn send(&self, command: Command) {
        self.handle.try_send(command).unwrap();
    }

    /// The last published snapshot, spelled as the TS `getQueueInformation` answer.
    pub fn info(&self) -> Value {
        let snapshot = self.handle.snapshot();
        let list = |items: &[Json]| items.iter().map(Json::to_value).collect::<Vec<_>>();
        json!({
            "elements": list(&snapshot.elements),
            "finished": list(&snapshot.finished),
            "state": snapshot.state.as_str(),
        })
    }

    /// The cancel of the download at the head of the last published queue. The TS cancel named no
    /// download and every recorded one is of the head.
    pub fn cancel_of_head(&self, remove_downloaded: bool) -> Command {
        let head = self.handle.snapshot().elements.into_iter().next();
        let text = |read: fn(&Json) -> Option<&str>| {
            let value = head.as_ref().and_then(read);
            value.unwrap_or_default().to_owned()
        };
        Command::Cancel {
            app_name: text(element::app_name),
            runner: text(element::runner),
            remove_downloaded,
        }
    }

    /// Sends one command and lets everything it causes happen.
    pub async fn run(&self, command: Command) {
        self.send(command);
        park().await;
    }

    pub async fn enqueue(&self, app: &str, runner: &str) {
        self.run(Command::Enqueue {
            element: Json::from(element_value(app, runner)),
        })
        .await;
    }

    pub async fn settle(&self, app: &str, status: &str) {
        self.fakes
            .runner
            .settle(app, &json!({ "resolve": { "status": status } }));
        park().await;
    }

    /// The synchronous part of one golden step.
    fn apply(&mut self, step: &Value) {
        let text = |key: &str| step[key].as_str().unwrap().to_owned();
        match step["do"].as_str().unwrap() {
            "enqueue" => self.send(Command::Enqueue {
                element: Json::from(step["element"].clone()),
            }),
            "remove" => self.send(Command::Remove {
                app_name: text("appName"),
            }),
            "pause" => self.send(Command::Pause),
            "resume" => self.send(Command::Resume),
            "cancel" => self.send(self.cancel_of_head(step["removeDownloaded"].as_bool().unwrap())),
            "startup" => self.send(Command::Startup),
            "online" => {
                let online = step["value"].as_bool().unwrap();
                self.fakes.host.set_online(online);
                self.send(Command::Online(online));
            }
            "progress" => self.send(Command::Progress {
                app: text("appName"),
                payload: Json::from(json!({
                    "appName": text("appName"), "status": "installing", "progress": step["payload"]
                })),
            }),
            "awaiting" => self.send(Command::AwaitingUser {
                app: text("appName"),
                value: step["value"].as_bool().unwrap(),
            }),
            "settle" => self.fakes.runner.settle(&text("appName"), &step["result"]),
            "restart" => self.restart(),
            "burst" => {
                for inner in step["steps"].as_array().unwrap() {
                    self.apply(inner);
                }
            }
            "info" => {}
            other => panic!("unknown step {other}"),
        }
    }

    /// Does one golden step and runs the queue on until it waits for something.
    pub async fn step(&mut self, step: &Value) {
        match step["do"].as_str().unwrap() {
            "advance" => {
                tokio::time::advance(Duration::from_millis(step["ms"].as_u64().unwrap())).await
            }
            // What the shell does at exit, where the TS paused a running queue first: mark the
            // quit, which has the queue abort its run, then abort everything.
            "quit" => {
                self.handle.mark_quitting();
                park().await;
                self.fakes.recorder.record(json!({ "kind": "abortAll" }));
            }
            _ => self.apply(step),
        }
        park().await;
        self.fakes.record_removed_files();
    }
}

/// An install element for `app`, as a case's `enqueue` step spells one.
pub fn element_value(app: &str, runner: &str) -> Value {
    json!({
        "type": "install",
        "addToQueueTime": 1000,
        "startTime": 0,
        "endTime": 0,
        "params": {
            "appName": app,
            "runner": runner,
            "path": "{home}/games",
            "platformToInstall": "osx",
            "gameInfo": { "app_name": app, "title": format!("Title of {app}"), "runner": runner },
        },
    })
}

fn store_path(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("download-manager.json")
}

fn boot(fakes: &Fakes, dir: &tempfile::TempDir) -> (DownloadsHandle, Arc<Store>) {
    let row = row_for_key(ROW_KEY).unwrap();
    let fails = Arc::clone(&fakes.store_fails);
    let writer: Writer = Arc::new(move |path, bytes, durability| {
        if fails.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("scripted write failure"));
        }
        write_atomic(path, bytes, durability)
    });
    let opened = StoreHost::with_writer(writer)
        .open_row(row, store_path(dir))
        .unwrap();
    let recorder = fakes.recorder.clone();
    let store = DownloadStore::new(Arc::clone(&opened)).observed(move |write| {
        let (op, key, value) = match write {
            StoreWrite::Set { key, value } => ("set", key, value.to_value()),
            StoreWrite::Delete { key } => ("delete", key, Value::Null),
        };
        recorder.record(json!({
            "kind": "store", "op": op, "store": ROW_KEY, "key": key, "value": value
        }));
    });
    (
        spawn_actor(fakes.ctx.clone(), store, QueueState::Idle),
        opened,
    )
}

/// The effects step `index` is expected to have: the recorded ones, or what the case's delta puts
/// in their place. A delta's `effects` maps a step index to a list whose items are either
/// `[step, from, to]` (that range of the recorded effects of that step, so a delta that only moves
/// or drops effects invents none) or a literal effect. A step the delta skips has none unless it
/// says otherwise.
fn expected_effects(recorded: &[Value], index: usize, delta: Option<&Value>) -> Vec<Value> {
    let as_recorded = recorded[index]["effects"].as_array().unwrap();
    let Some(delta) = delta else {
        return as_recorded.clone();
    };
    let Some(items) = delta["effects"][index.to_string()].as_array() else {
        return if skips(Some(delta), index) {
            Vec::new()
        } else {
            as_recorded.clone()
        };
    };
    let mut effects = Vec::new();
    for item in items {
        match item.as_array() {
            Some(range) => {
                let at = |i: usize| range[i].as_u64().unwrap() as usize;
                let from = recorded[at(0)]["effects"].as_array().unwrap();
                effects.extend_from_slice(&from[at(1)..at(2)]);
            }
            None => effects.push(item.clone()),
        }
    }
    effects
}

/// Whether the case's delta leaves input step `index` out: a `settle` of a runner call that the
/// fix does not make.
fn skips(delta: Option<&Value>, index: usize) -> bool {
    let skipped = delta.and_then(|delta| delta["skip"].as_array());
    skipped.is_some_and(|steps| steps.contains(&json!(index)))
}

/// What `key` of the case is expected to be: the delta's replacement, which must differ from the
/// recording, or else the recording.
fn expected<'a>(what: &str, recorded: &'a Value, replacement: Option<&'a Value>) -> &'a Value {
    match replacement {
        Some(replacement) => {
            assert!(
                replacement != recorded,
                "{what}: the delta replaces it with what the TS recorded"
            );
            replacement
        }
        None => recorded,
    }
}

/// Applies a case's `deltas.json` entry to one recorded effect. Answers whether it changed it.
fn apply_delta(effect: &mut Value, delta: &Value) -> bool {
    let prefix = &delta["logPrefix"];
    if prefix.is_null() || effect["kind"] != json!("log") || effect["prefix"] != prefix["from"] {
        return false;
    }
    effect["prefix"] = prefix["to"].clone();
    true
}

/// Replays one case of `family` through the actor and compares it, step by step, with what the TS
/// recorded: every effect of every kind in order, each `info` answer, the store file afterwards and
/// the runner calls left unanswered.
///
/// Two rules, and no other difference: the case's `deltas.json` entry is applied to the recording
/// (a `logPrefix`, `effects` per step, `skip`, `results` per step, `file`, `pending`), and a recorded `steaminstall_delete_cancelled` request is compared by its app id (the known
/// installs and protected roots in it are built by the shell's adapter).
pub async fn replay_scenario(family: &str, name: &str, golden: &Value) {
    let mut scenario = Scenario::new(&golden["input"]);
    park().await;
    scenario.fakes.recorder.take();
    let deltas = super::deltas(family);
    let delta = deltas.get(name);
    let mut deltas_applied = 0;
    let inputs = golden["input"]["steps"].as_array().unwrap();
    let recorded = golden["steps"].as_array().unwrap();
    assert_eq!(inputs.len(), recorded.len());
    for (index, (step, want)) in inputs.iter().zip(recorded).enumerate() {
        if skips(delta, index) {
            deltas_applied += 1;
        } else {
            scenario.step(step).await;
        }
        let kind = step["do"].as_str().unwrap();
        let what = format!("{family}/{name}, step {index} ({kind})");
        let mut effects = expected_effects(recorded, index, delta);
        if delta.is_some_and(|delta| !delta["effects"][index.to_string()].is_null()) {
            assert!(
                json!(effects) != want["effects"],
                "{what}: the delta replaces the effects with what the TS recorded"
            );
            deltas_applied += 1;
        }
        for effect in &mut effects {
            if let Some(delta) = delta {
                deltas_applied += usize::from(apply_delta(effect, delta));
            }
            if effect["channel"] == json!("steaminstall_delete_cancelled") {
                effect["args"] = json!([{ "appId": effect["args"][0]["appId"] }]);
            }
        }
        let got = scenario.fakes.recorder.take();
        super::assert_json_eq(&what, &Value::Array(got), &Value::Array(effects));
        if let Some(result) = want.get("result") {
            let replacement = delta.and_then(|d| d["results"].get(index.to_string()));
            deltas_applied += usize::from(replacement.is_some());
            let result = expected(&what, result, replacement);
            super::assert_json_eq(&format!("{what}: info"), &scenario.info(), result);
        }
    }
    let case = format!("{family}/{name}");
    let file = delta.and_then(|d| d.get("file"));
    let pending = delta.and_then(|d| d.get("pending"));
    deltas_applied += usize::from(file.is_some()) + usize::from(pending.is_some());
    super::assert_json_eq(
        &format!("{family}/{name}: the store file"),
        &scenario.file(),
        expected(&case, &golden["file"], file),
    );
    assert_eq!(
        &json!(scenario.fakes.runner.pending()),
        expected(&case, &golden["pending"], pending),
        "{family}/{name}: the runner calls left unanswered"
    );
    assert_eq!(
        delta.is_some(),
        deltas_applied > 0,
        "{family}/{name}: a recorded delta must change something"
    );
}

/// Runs `test` on a runtime of its own: a paused clock at zero and no task of another case's.
pub fn on_paused_runtime<F: std::future::Future<Output = ()>>(
    test: impl FnOnce() -> F + Send + 'static,
) {
    let ran = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap();
        runtime.block_on(test());
    })
    .join();
    if let Err(panic) = ran {
        std::panic::resume_unwind(panic);
    }
}
