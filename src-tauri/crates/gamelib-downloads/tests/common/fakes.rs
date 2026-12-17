//! The download manager's ports, scripted from one golden case.
//!
//! Every fake records what it is asked to do into one shared [`Recorder`], in the JSON shape the TS
//! oracle's harness recorded effects in, so a replay compares the two lists directly. Answers come
//! from the case's `input`: whether the app is online, the `rust` answers, the `games`, the
//! `controllers` with a registered abort and the fixture `files`. A runner call blocks until a
//! `settle` step ends it.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element;
use gamelib_downloads::handle::QueueState;
use gamelib_downloads::ports::{
    BoxFuture, CancelDelete, Clock, Dialog, DownloadsCtx, Emitter, Host, RunError, RunOutcome,
    Runner,
};
use gamelib_i18n::Catalog;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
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
    answer: oneshot::Sender<RunOutcome>,
}

/// Records each call, and answers an `install` or `update` when [`FakeRunner::settle`] does.
pub struct FakeRunner {
    recorder: Recorder,
    controllers: Vec<String>,
    pending: Mutex<Vec<PendingRun>>,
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
    fn call(&self, op: &'static str, element: &Json, args: Value) -> BoxFuture<RunOutcome> {
        let app = element::app_name(element).unwrap().to_owned();
        let runner = element::runner(element).unwrap().to_owned();
        self.recorder.record(json!({
            "kind": "runner", "op": op, "runner": runner, "appName": app, "args": [args]
        }));
        let (answer, answered) = oneshot::channel();
        self.pending.lock().unwrap().push(PendingRun {
            op,
            runner,
            app,
            answer,
        });
        Box::pin(async move {
            match answered.await {
                Ok(outcome) => outcome,
                Err(_) => std::future::pending().await,
            }
        })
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
            }),
            ..RunOutcome::of(element::DmStatus::Error)
        };
    }
    let resolve = &result["resolve"];
    let text = |key: &str| resolve.get(key).and_then(Value::as_str);
    let error = (text("error").is_some() || text("errorAction").is_some()).then(|| RunError {
        message: text("error").unwrap_or_default().to_owned(),
        action: text("errorAction").map(str::to_owned),
        timed_out: false,
    });
    RunOutcome {
        status: element::DmStatus::parse(text("status").unwrap()).unwrap(),
        deferred_to_setup: resolve["deferredToSetup"] == json!(true),
        handed_off_to_steam: resolve["handedOffToSteam"] == json!(true),
        error,
    }
}

impl Runner for FakeRunner {
    fn install(&self, element: Json, _cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        let args = call_args(&element, INSTALL_ARGS);
        self.call("install", &element, args)
    }

    fn update(&self, element: Json, _cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        let args = call_args(&element, UPDATE_ARGS);
        self.call("update", &element, args)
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
    online: bool,
    /// Per channel, the scripted answers in order; the last one repeats.
    rust: Mutex<HashMap<String, VecDeque<Value>>>,
    games: Map<String, Value>,
    home: tempfile::TempDir,
}

impl FakeHost {
    fn answer(&self, channel: &str, default: Value) -> Value {
        let mut rust = self.rust.lock().unwrap();
        match rust.get_mut(channel) {
            Some(answers) if answers.len() > 1 => answers.pop_front().unwrap(),
            Some(answers) => answers.front().cloned().unwrap(),
            None => default,
        }
    }
}

impl Host for FakeHost {
    fn online(&self) -> bool {
        self.online
    }

    fn epic_outage(&self) -> BoxFuture<bool> {
        self.recorder.record(json!({
            "kind": "rust", "channel": "launch_epic_service_offline", "args": [null]
        }));
        let answer = self.answer("launch_epic_service_offline", json!({ "resolve": false }));
        Box::pin(async move { answer["resolve"] == json!(true) })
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

    fn size_text(&self, _element: Json) -> BoxFuture<Result<String, String>> {
        Box::pin(async { Ok("?? MB".to_owned()) })
    }

    fn gog_redist_element(&self, _element: Json) -> BoxFuture<Result<Option<Json>, String>> {
        Box::pin(async { Ok(None) })
    }

    fn steam_head_installed(&self, _element: Json) -> BoxFuture<bool> {
        Box::pin(async { false })
    }

    fn cancel_delete(&self, _element: Json) -> BoxFuture<CancelDelete> {
        Box::pin(async { CancelDelete::Done })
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
    }
}

fn record_log(recorder: &Recorder, level: Level, message: &str) {
    recorder.record(json!({
        "kind": "log",
        "level": level.as_str(),
        "prefix": Prefix::DownloadManager.as_str(),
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
        });
        let host = Arc::new(FakeHost {
            recorder: recorder.clone(),
            online: input["online"].as_bool().unwrap_or(true),
            rust: Mutex::new(rust),
            games: input["games"].as_object().cloned().unwrap_or_default(),
            home,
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
            catalog: Arc::new(Catalog::load(&locales, "en")),
            shutdown: Shutdown::new(),
        };
        Fakes {
            recorder,
            runner,
            host,
            ctx,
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
