//! The bottled_provision family (96.3-07) replayed through the Rust bottled-Steam setup
//! (`bottled::provision::provision_with`, 96.3-08), held to the TypeScript goldens `steamBridgeBottledProvision.oracle.test.ts`
//! recorded from the real `provisionBottle` over the bottled rig's fake HOME.
//!
//! **What is replayed (96.3-08: every case).** All sixteen recorded cases ([`REPLAYED`]): the fresh bottle (the tracer, three
//! steps: the setup and the installer's raise loop's two runs), the five refusals and failures (an unsafe name, the shared
//! GOG/Epic bottle, a non-CrossOver engine, CrossOver missing, the create that leaves no `cxbottle.conf`, the create that
//! throws), the failed download, the failed installer start, the ready short-circuit, the half-provisioned resume, payload
//! reuse on a second setup, `provisioned: true` when `steam.exe` is there at the end, the given engine stored, the Wine check
//! that corrects the engine, and the stale-win32 recreate. There is no list of cases left for later: the replay fails when a
//! recorded case is not in [`REPLAYED`], when a listed case is not recorded, and when the steps replayed are not the steps
//! recorded ([`STEPS_TOTAL`], [`STEPS_REPLAYED`]). [`DELTAS`] names the cases whose replay differs from the recording and
//! `bottled_provision/deltas.json` records why.
//!
//! **How a step is held.** The unit is the recorded STEP, on a current-thread tokio runtime with a paused clock. A `provision`
//! step calls the Rust setup over scripted ports; an `advance` step moves the clock `input.ms`, `input.times` times, with each
//! scripted `osascript` answer queued, letting the installer's raise loop run. A step is held to:
//! - the setup's answer (`{ status, error?, errorCode? }`);
//! - the ordered timeline of `rust` (the CrossOver lookup and its hints), `row` (each write to the Steam bottle's row, in
//!   order), `engine` (the create), `frame` (`steamSetupDownloadProgress`), `download`, `winecheck`, `wine` (the installer's
//!   spawn: command parts, `wait`, `protonVerb`, `skipPrefixCheckIKnowWhatImDoing`, the start folder and the composed
//!   settings), and `osascript` events, each with its virtual time;
//! - the row's `bottleName`, `wineCrossoverBottle`, `provisioned` and `wineVersion` after the step;
//! - the files the step created or removed under the fake HOME, and the step's own `atMs`;
//! - every scripted answer consumed and none asked for that the case did not script.
//!
//! **Documented deltas.** Three cases differ from the recording. `stale-win32-recreate` is PD-03 (the recreate is not ported).
//! `ready-bottle-short-circuits` and `steam-exe-present-sets-provisioned` recorded the TypeScript's `provisioned: true` write into
//! the Steam bottle's row, which the Rust no longer makes (IN-10: `steamBottleStatus` answers `facts::is_ready` since 96.3-21,
//! so no reader of the flag remains). `the_ready_and_steam_exe_cases_replay_without_a_readiness_flag_in10` removes only those
//! recorded `provisioned` row events and the row's `provisioned` value and holds every other event.
//!
//! **Seam translations (not behaviour deltas).**
//! - The create moved from a `cxbottle --create` spawn of the TypeScript to the engine's capped `engine_bottle_create_crossover`
//!   op (120 s, it kills the wineserver and removes only a bottle it made). The recorded `spawn` event of `cxbottle --create
//!   --bottle <name> --template win10_64` is read as the `engine` event of that op with the bottle's name and the bin
//!   directory of the recorded command. The engine's answer for a failed create carries a `crossover-create-failed` code the
//!   TypeScript did not send; the setup drops it (the answer holds the text only).
//! - The TypeScript's failure texts carry the JavaScript stringification of a thrown error (`Failed to download SteamSetup.exe:
//!   Error: network down`); the Rust text carries the port's word (`...: network down`). The recorded text is read without
//!   that `Error: `.
//! - The replay's fetch port stands in for `gamelib-steamsvc`'s `PayloadFetcher` of kind `steam-bottle` (whose frames and
//!   per-instance memory its own tests hold): it sends the recorded frames around the recorded download and remembers a
//!   whole download as the fetcher does, so the second setup of `payload-reused-by-a-second-setup` fetches nothing.
//! - The TypeScript read the CrossOver install through two locators (one recorded as the Rust call `engine_cx_resolve_bin_dir`,
//!   the other a TypeScript lookup the rig answered with nothing). The Rust setup has the one `CrossoverLocator` port: its
//!   first call in a step is the recorded `rust` event, a later one (the settings composition) finds nothing, as the rig's did.
//! - The replay's `DetectedEngines` holds the case's own `opts.wineVersion` record (its `bin` home-expanded) as the one
//!   detected engine, because the recording kept only what the TypeScript was given: the TypeScript took any engine, the Rust
//!   takes a detected one (PD-10) and stores the detected record (96.3 review IN-03), which here is that same object, so the
//!   row events are the recorded ones.
//! - The recorded `steam_store/config.json` is the TypeScript store's own file; the row is a port here, so that file is not held.
//! - The Wine check's synthetic `GameInfo` is the shell port's own construction; the replay rebuilds its fixed shape from the
//!   app name the setup hands the port.
//! - Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name; the Rust names a word and
//!   never a path (T-28-04).
//!
//! **The silent installer (quick 261230-bsh), a deliberate change in every case that reaches the installer.** The TypeScript
//! opened the installer's window and answered at once; the Rust runs it with `/S`, waits for it and then starts Steam. The
//! recording is read through that change and through nothing else:
//! - the installer's recorded command gains the `/S`;
//! - the rig's installer leaves `steam.exe` and ends. Where the recording's did not (it was still being clicked through), the
//!   file is taken back after the step, so the files and a second setup are the recorded ones;
//! - the first start of `steam.exe` is taken out of the timeline and held on its own: exactly one, right after the
//!   installer, in every step whose installer ran, and none in any other;
//! - the installer's raise loop is gone with its window, so the two recorded `osascript` runs are expected not to happen.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use common::tree::list_files;
use common::{load_family, report, Case, FakeHome, Step};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottled::provision::{provision_with, ProvisionArgs, STEAM_SETUP_EXE_URL};
use gamelib_steambridge::bottled::{
    BottleConfig, BottleWineCheck, BottledCtx, CrossoverLocator, DetectedEngines, GlobalSettings,
    ScriptRaiser, SetupPayload, WineCheckAnswer,
};
use gamelib_steambridge::ports::BridgeEngine;
use gamelib_steambridge::session::ports::{WineChild, WineExit, WineLaunch, WineLaunchSpec};
use gamelib_steambridge::session::SessionCtx;
use serde_json::{json, Value};
use tokio::time::Instant;

const FAMILY: &str = "bottled_provision";

/// The floor the test itself carries: the recorder's own case floor, so lowering `MANIFEST.json` alone cannot weaken it.
const BOTTLED_PROVISION_FLOOR: usize = 16;

/// The cases this file replays: every recorded case.
const REPLAYED: &[&str] = &[
    "create-leaves-no-conf",
    "create-throws",
    "crossover-missing",
    "download-fails",
    "half-provisioned-resumes",
    "installer-launch-fails",
    "non-crossover-engine-refused",
    "payload-reused-by-a-second-setup",
    "provision-fresh-bottle",
    "ready-bottle-short-circuits",
    "shared-wine-bottle-refused",
    "stale-win32-recreate",
    "steam-exe-present-sets-provisioned",
    "unsafe-name-refused",
    "wine-check-corrects-and-stores",
    "wine-version-given-is-stored",
];

/// The steps the recording holds for [`REPLAYED`].
const STEPS_TOTAL: usize = 19;

/// The steps replayed: every one.
const STEPS_REPLAYED: usize = 19;

/// The cases replayed as a documented delta from the recording (`bottled_provision/deltas.json`): PD-03 and the two IN-10
/// cases (the recorded `provisioned: true` write the Rust no longer makes).
const DELTAS: [&str; 3] = [
    "ready-bottle-short-circuits",
    "stale-win32-recreate",
    "steam-exe-present-sets-provisioned",
];

/// The Steam bottle's row keys the recording holds after every step.
const ROW_KEYS: [&str; 4] = [
    "bottleName",
    "wineCrossoverBottle",
    "provisioned",
    "wineVersion",
];

/// The JavaScript stringification of a thrown error, which the TypeScript's failure text carries.
const JS_ERROR_PREFIX: &str = "Error: ";

/// The TypeScript's own store file, which the Rust row (a port) does not write.
const TS_STORE_FILE: &str = "<HOME>/Library/Application Support/GameLib/steam_store/config.json";

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a step scripted: the answers each port gives, in the order the setup asks for them.
#[derive(Default)]
struct Script {
    /// The CrossOver lookups: `Some(bin dir)` or `None` for not found.
    bin_dir: VecDeque<Option<String>>,
    /// The create's answers, as recorded.
    create: VecDeque<Value>,
    /// The downloads' answers, as recorded.
    downloads: VecDeque<Value>,
    /// The Wine checks' answers, as recorded.
    wine_checks: VecDeque<Value>,
    /// The word the installer's wine spawn refuses with.
    refuse: Option<String>,
    /// Files (absolute) the installer's spawn leaves behind.
    leaves: Vec<PathBuf>,
    /// The osascript answers.
    osascript: VecDeque<String>,
    /// Whether the CrossOver locator has answered in this step already.
    located: bool,
    /// Asks nobody scripted an answer for.
    unscripted: Vec<String>,
}

/// The one ordered record of what a setup did, with virtual time, and the scripted answers of the ports.
struct Timeline {
    t0: Instant,
    home: PathBuf,
    events: Mutex<Vec<Value>>,
    script: Mutex<Script>,
    row: Mutex<HashMap<String, Value>>,
    /// The size of the installer the fetch port downloaded whole (the `PayloadFetcher`'s memory).
    downloaded: Mutex<Option<u64>>,
    /// The last virtual time a runtime thread read.
    seen_ms: std::sync::atomic::AtomicU64,
    /// The engines the case's `opts.wineVersion` names.
    detected: Mutex<Vec<Value>>,
    global: Value,
}

impl Timeline {
    /// The virtual time in ms. Inside the runtime it is the paused clock's; a plain OS thread (the setup runs its CrossOver
    /// lookup and the engine's create on one) has no runtime clock to read, so it reads the last time the runtime saw. The
    /// setup moves the clock nowhere, so that is the same instant.
    fn at_ms(&self) -> u64 {
        if tokio::runtime::Handle::try_current().is_ok() {
            let ms = u64::try_from(self.t0.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.seen_ms.store(ms, std::sync::atomic::Ordering::SeqCst);
            ms
        } else {
            self.seen_ms.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    fn add(&self, kind: &str, detail: Value) {
        locked(&self.events).push(json!({ "atMs": self.at_ms(), "kind": kind, "detail": detail }));
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.events))
    }

    fn unscripted(&self, what: &str) {
        locked(&self.script).unscripted.push(what.to_string());
    }
}

/// The Steam bottle's row, every write on the timeline.
struct Row(Arc<Timeline>);

impl BottleConfig for Row {
    fn get(&self, key: &str) -> Option<Value> {
        locked(&self.0.row).get(key).cloned()
    }

    fn set(&self, key: &str, value: Value) -> Result<(), String> {
        self.0.add("row", json!({ "key": key, "value": value }));
        locked(&self.0.row).insert(key.to_string(), value);
        Ok(())
    }
}

struct Global(Value);

impl GlobalSettings for Global {
    fn settings(&self) -> Value {
        self.0.clone()
    }
}

/// The CrossOver locator: the step's first call is the recorded `rust` call, a later one finds nothing.
struct Locator(Arc<Timeline>);

impl CrossoverLocator for Locator {
    fn wine(&self, hints: &[String]) -> Option<Value> {
        let first = {
            let mut script = locked(&self.0.script);
            std::mem::replace(&mut script.located, true)
        };
        if first {
            return None;
        }
        self.0.add(
            "rust",
            json!({ "channel": "engine_cx_resolve_bin_dir", "args": [{ "hintWineBins": hints }] }),
        );
        let answer = locked(&self.0.script).bin_dir.pop_front();
        match answer {
            Some(Some(dir)) => Some(json!({
                "bin": format!("{dir}/wine"),
                "name": "CrossOver",
                "type": "crossover",
            })),
            Some(None) => None,
            None => {
                self.0.unscripted("a CrossOver lookup");
                None
            }
        }
    }
}

struct Engines(Arc<Timeline>);

impl DetectedEngines for Engines {
    fn detected(&self) -> Vec<Value> {
        locked(&self.0.detected).clone()
    }
}

/// The engine's ops: only the capped CrossOver create is asked for, and it makes the files a real create makes.
struct Engine(Arc<Timeline>);

impl BridgeEngine for Engine {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.0
            .add("engine", json!({ "op": op, "args": args.clone() }));
        if op != "engine_bottle_create_crossover" {
            self.0.unscripted(&format!("the engine op {op}"));
            return Err("unscripted-engine-op".to_string());
        }
        let name = args["bottleName"].as_str().unwrap_or_default().to_string();
        let answer = locked(&self.0.script).create.pop_front();
        let Some(answer) = answer else {
            self.0.unscripted("a create");
            return Err("unscripted-create".to_string());
        };
        let failed = |text: String| json!({ "status": "error", "errorCode": "crossover-create-failed", "error": text });
        if let Some(seed) = answer["seed"].as_object() {
            for (relative, text) in seed {
                let path = relative
                    .split('/')
                    .fold(self.0.home.clone(), |path, part| path.join(part));
                std::fs::create_dir_all(path.parent().expect("a parent")).expect("seed dir");
                std::fs::write(&path, text.as_str().unwrap_or_default()).expect("seed file");
            }
            return Ok(json!({ "status": "done", "createdHere": true }));
        }
        if let Some(text) = answer["rejects"].as_str() {
            return Ok(failed(format!(
                "Failed to create CrossOver bottle \"{name}\": {text}"
            )));
        }
        Ok(failed(format!(
            "Failed to create CrossOver bottle \"{name}\""
        )))
    }
}

/// The installer fetch: the frames around the recorded download, and a whole download remembered.
struct Payload(Arc<Timeline>);

impl Payload {
    fn frame(&self, state: &str, bytes: u64, percent: u64) {
        self.0.add(
            "frame",
            json!({
                "channel": "steamSetupDownloadProgress",
                "args": [{ "kind": "steam-bottle", "state": state, "bytes": bytes, "percent": percent }],
            }),
        );
    }
}

impl SetupPayload for Payload {
    fn fetch(&self, url: &str, dest: &Path) -> BoxFuture<Result<(), String>> {
        let timeline = self.0.clone();
        let this = Payload(self.0.clone());
        let (url, dest) = (url.to_string(), dest.to_path_buf());
        Box::pin(async move {
            let remembered = *locked(&timeline.downloaded);
            if let Some(size) = remembered {
                if std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == size) {
                    return Ok(());
                }
            }
            *locked(&timeline.downloaded) = None;
            let answer = locked(&timeline.script).downloads.pop_front();
            let Some(answer) = answer else {
                timeline.unscripted("a download");
                return Err("unscripted-download".to_string());
            };
            let progress: Vec<(u64, u64)> = answer["progress"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|entry| {
                    (
                        entry[0].as_u64().unwrap_or_default(),
                        entry[2].as_u64().unwrap_or_default(),
                    )
                })
                .collect();
            this.frame("running", 0, 0);
            let rejects = answer["rejects"].as_str().map(str::to_string);
            timeline.add(
                "download",
                json!({
                    "url": url,
                    "dest": dest.to_string_lossy(),
                    "options": ["progressCallback"],
                    "outcome": match &rejects {
                        Some(text) => format!("rejected: {text}"),
                        None => "wrote file".to_string(),
                    },
                }),
            );
            for (bytes, percent) in &progress {
                this.frame("running", *bytes, *percent);
            }
            let (last_bytes, last_percent) = progress.last().copied().unwrap_or((0, 0));
            match rejects {
                Some(text) => {
                    this.frame("error", last_bytes, last_percent);
                    if let Some(partial) = answer["partial"].as_str() {
                        std::fs::write(&dest, partial).expect("the cut file");
                    }
                    Err(text)
                }
                None => {
                    std::fs::write(&dest, "MZ the installer").expect("the installer");
                    this.frame("done", last_bytes, 100);
                    *locked(&timeline.downloaded) = std::fs::metadata(&dest).ok().map(|m| m.len());
                    Ok(())
                }
            }
        })
    }
}

/// The Wine check: the recorded outcome, and the settings it was handed on the timeline.
struct WineCheck(Arc<Timeline>);

impl BottleWineCheck for WineCheck {
    fn check(&self, app_name: &str, settings: Value) -> BoxFuture<Result<WineCheckAnswer, String>> {
        let timeline = self.0.clone();
        let app_name = app_name.to_string();
        Box::pin(async move {
            let answer = locked(&timeline.script).wine_checks.pop_front();
            let Some(answer) = answer else {
                timeline.unscripted("a Wine check");
                return Err("unscripted-wine-check".to_string());
            };
            let ok = answer["ok"].as_bool().unwrap_or(false);
            let corrected = answer.get("correctTo").filter(|v| !v.is_null()).cloned();
            timeline.add(
                "winecheck",
                json!({
                    "gameInfo": {
                        "runner": "steam",
                        "app_name": app_name,
                        "art_cover": "",
                        "art_square": "",
                        "install": {},
                        "is_installed": false,
                        "title": "GameLib Steam Bottle",
                        "canRunOffline": true,
                    },
                    "gameSettings": settings,
                    "outcome": format!(
                        "{}{}",
                        if ok { "ok" } else { "not ok" },
                        if corrected.is_some() { ", corrected the wine" } else { "" }
                    ),
                }),
            );
            Ok(WineCheckAnswer {
                ok,
                wine_version: corrected.or_else(|| settings.get("wineVersion").cloned()),
            })
        })
    }
}

impl ScriptRaiser for Timeline {
    fn run(&self, script: &str) -> BoxFuture<Result<String, String>> {
        let answer = locked(&self.script).osascript.pop_front();
        match answer {
            Some(answer) => {
                self.add(
                    "osascript",
                    json!({
                        "args": ["-e"],
                        "script": script,
                        "outcome": format!("answered {}", Value::String(answer.clone())),
                    }),
                );
                Box::pin(std::future::ready(Ok(answer)))
            }
            None => {
                self.unscripted("an osascript run");
                Box::pin(std::future::ready(Err("unscripted".to_string())))
            }
        }
    }
}

impl WineLaunch for Timeline {
    fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
        let wine = &spec.settings.wine_version;
        self.add(
            "wine",
            json!({
                "commandParts": spec.command_parts,
                "wait": spec.wait,
                "protonVerb": spec.proton_verb,
                "skipPrefixCheckIKnowWhatImDoing": spec.skip_prefix_check,
                "startFolder": if spec.start_folder.is_empty() { Value::Null } else { json!(spec.start_folder) },
                "gameSettings": {
                    "wineVersion": serde_json::to_value(wine).unwrap_or(Value::Null),
                    "winePrefix": spec.settings.wine_prefix,
                    "enableEsync": spec.settings.enable_esync,
                    "showFps": spec.settings.show_fps,
                    "wineCrossoverBottle": spec.settings.wine_crossover_bottle,
                },
            }),
        );
        if let Some(word) = locked(&self.script).refuse.clone() {
            return Err(word);
        }
        for path in locked(&self.script).leaves.clone() {
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("leave dir");
            std::fs::write(&path, "MZ").expect("a file the installer leaves");
        }
        // The silent installer ends by itself; Steam runs on.
        let installer = spec.command_parts[0].ends_with("/SteamSetup.exe");
        let exit: BoxFuture<WineExit> = if installer {
            Box::pin(std::future::ready(WineExit {
                code: Some(0),
                error: None,
            }))
        } else {
            Box::pin(std::future::pending())
        };
        Ok(WineChild { exit })
    }
}

/// What one case's replay is made of.
struct Rig {
    home: FakeHome,
    session: Arc<SessionCtx>,
    bottled: Arc<BottledCtx>,
    timeline: Arc<Timeline>,
}

impl Rig {
    fn new(case: &Case) -> Rig {
        let home = FakeHome::for_case(case);
        let row: HashMap<String, Value> = case
            .seed_stores()
            .get("steam_bottle_config")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, v)| (k.clone(), home.expand(v))).collect())
            .unwrap_or_default();
        let timeline = Arc::new(Timeline {
            t0: Instant::now(),
            home: home.path().to_path_buf(),
            events: Mutex::new(Vec::new()),
            script: Mutex::new(Script::default()),
            row: Mutex::new(row),
            downloaded: Mutex::new(None),
            seen_ms: std::sync::atomic::AtomicU64::new(0),
            detected: Mutex::new(Vec::new()),
            global: home.expand(case.seed_config().unwrap_or(&Value::Null)),
        });
        let shutdown = Shutdown::new();
        let session = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_platform(case.platform())
                .with_user_home(home.path().to_path_buf())
                .with_engine(Arc::new(Engine(timeline.clone())))
                .with_wine(timeline.clone())
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        let bottled = Arc::new(
            BottledCtx::new(shutdown, home.path().to_path_buf())
                .with_config(Arc::new(Row(timeline.clone())))
                .with_global(Arc::new(Global(timeline.global.clone())))
                .with_crossover(Arc::new(Locator(timeline.clone())))
                .with_script_raiser(timeline.clone())
                .with_steam_support_path(
                    home.path()
                        .join("Library/Application Support/GameLib/steam_store"),
                )
                .with_payload(Arc::new(Payload(timeline.clone())))
                .with_wine_check(Arc::new(WineCheck(timeline.clone())))
                .with_engines(Arc::new(Engines(timeline.clone()))),
        );
        Rig {
            home,
            session,
            bottled,
            timeline,
        }
    }
}

/// Keeps the paused clock still until it is dropped, so only an `advance` step moves it. The setup awaits its port calls on
/// plain OS threads, which tokio's paused clock does not see: with every task idle it would jump to the next timer (the
/// raise loop's) while such a thread still works. A blocking-pool task that has not finished is what holds it.
struct HeldClock(#[allow(dead_code)] std::sync::mpsc::Sender<()>);

fn hold_clock() -> HeldClock {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    drop(tokio::task::spawn_blocking(move || rx.recv()));
    HeldClock(tx)
}

/// Lets the tasks run: a few yields, no clock move.
async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// Moves the clock `ms` and lets the tasks run.
async fn tick(ms: u64) {
    tokio::time::advance(std::time::Duration::from_millis(ms)).await;
    settle().await;
}

/// The recorded text without the JavaScript `Error: ` the TypeScript's stringification added after a `: `.
fn without_js_error_prefix(answer: &Value) -> Value {
    let mut answer = answer.clone();
    if let Some(text) = answer["error"].as_str() {
        answer["error"] = json!(text.replace(&format!(": {JS_ERROR_PREFIX}"), ": "));
    }
    answer
}

/// Whether `event` is a wine start of the program whose path ends in `program`.
fn is_wine_start_of(event: &Value, program: &str) -> bool {
    event["kind"] == "wine"
        && event["detail"]["commandParts"][0]
            .as_str()
            .is_some_and(|part| part.ends_with(program))
}

/// The recorded events with the create's `cxbottle --create` spawn read as the engine op that replaced it.
fn recorded_events(step: &Step) -> Vec<Value> {
    step.result()["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|event| event["kind"] != "osascript")
        .map(|event| {
            let detail = &event["detail"];
            if is_wine_start_of(event, "/SteamSetup.exe") {
                let mut silent = event.clone();
                if let Some(parts) = silent["detail"]["commandParts"].as_array_mut() {
                    parts.push(json!("/S"));
                }
                return silent;
            }
            let is_create = event["kind"] == "spawn"
                && detail["command"]
                    .as_str()
                    .is_some_and(|c| c.ends_with("/cxbottle"))
                && detail["args"][0] == "--create";
            if !is_create {
                return event.clone();
            }
            let command = detail["command"].as_str().unwrap_or_default();
            let bin_dir = command.rsplit_once('/').map_or("", |(dir, _)| dir);
            json!({
                "atMs": event["atMs"],
                "kind": "engine",
                "detail": {
                    "op": "engine_bottle_create_crossover",
                    "args": { "bottleName": detail["args"][2], "binDir": bin_dir },
                },
            })
        })
        .collect()
}

/// Files the step's TypeScript recorded that the Rust row (a port) does not write.
fn recorded_files(listed: Vec<Value>) -> BTreeSet<String> {
    listed
        .iter()
        .filter_map(Value::as_str)
        .filter(|path| *path != TS_STORE_FILE)
        .map(str::to_string)
        .collect()
}

/// The `steam.exe` an installer of this step puts in the bottle the step names.
fn installed_steam_exe(rig: &Rig, step: &Step) -> PathBuf {
    let name = step.input()["opts"]["bottleName"]
        .as_str()
        .unwrap_or("GameLibSteam");
    gamelib_steaminstall::bridge_facts::bottle_dir(rig.home.path(), name)
        .join("drive_c/Program Files (x86)/Steam/steam.exe")
}

/// Scripts the step's answers from its recorded input.
fn script_step(rig: &Rig, step: &Step, expected_created: &BTreeSet<String>) {
    let input = step.input();
    let answers = &input["answers"];
    let home = &rig.home;
    let mut script = locked(&rig.timeline.script);
    *script = Script::default();
    for dir in answers["binDir"].as_array().into_iter().flatten() {
        script
            .bin_dir
            .push_back(dir.as_str().map(|d| home.expand_text(d)));
    }
    for answer in answers["cxbottle"].as_array().into_iter().flatten() {
        script.create.push_back(home.expand(answer));
    }
    for answer in answers["downloads"].as_array().into_iter().flatten() {
        script.downloads.push_back(answer.clone());
    }
    for answer in answers["wineChecks"].as_array().into_iter().flatten() {
        script.wine_checks.push_back(home.expand(answer));
    }
    // A recorded installer that failed to start: the word the spawn refuses with is the recorded text's.
    if let Some(text) = step.result()["answer"]["error"].as_str() {
        if let Some(tail) = text.strip_prefix("Failed to launch SteamSetup.exe inside the bottle: ")
        {
            script.refuse = Some(
                tail.strip_prefix(JS_ERROR_PREFIX)
                    .unwrap_or(tail)
                    .to_string(),
            );
        }
    }
    // The installer leaves the `steam.exe` the recording shows appearing (the rig's `wineLeaves`), else the default
    // bottle's, which `replay_step` takes back.
    script.leaves = expected_created
        .iter()
        .filter(|path| path.ends_with("/steam.exe"))
        .map(|path| PathBuf::from(home.expand_text(path)))
        .collect();
    if script.leaves.is_empty() {
        script.leaves = vec![installed_steam_exe(rig, step)];
    }
    drop(script);
    let mut record = input["opts"]["wineVersion"].clone();
    if let Some(bin) = record["bin"].as_str().map(|bin| home.expand_text(bin)) {
        record["bin"] = Value::String(bin);
    }
    *locked(&rig.timeline.detected) = if record.is_object() {
        vec![record]
    } else {
        Vec::new()
    };
}

/// One step: drives the Rust setup or the raise loop as the recorded step drove the TypeScript, then answers every difference.
async fn replay_step(case: &str, index: usize, step: &Step, rig: &mut Rig) -> Vec<String> {
    let at = format!("{case} step {index} ({})", step.op());
    let mut found: Vec<String> = Vec::new();
    rig.timeline.take();
    let _ = rig.timeline.at_ms();
    let before = list_files(rig.home.path());
    let expected_created = recorded_files(step.files_created());
    let expected_removed = recorded_files(step.files_removed());
    script_step(rig, step, &expected_created);

    match step.op() {
        "provision" => {
            let opts = &step.input()["opts"];
            let args = ProvisionArgs {
                bottle_name: opts["bottleName"].as_str().map(str::to_string),
                wine_version: opts
                    .get("wineVersion")
                    .filter(|v| !v.is_null())
                    .map(|v| rig.home.expand(v)),
            };
            let answered = provision_with(&rig.session, &rig.bottled, args)
                .await
                .to_json();
            let want = without_js_error_prefix(&step.result()["answer"]);
            if answered != want {
                found.push(format!(
                    "{at}: the setup answered {answered}, the recording holds {want}"
                ));
            }
            settle().await;
        }
        "advance" => {
            let ms = step.input()["ms"].as_u64().unwrap_or(0);
            let times = step.input()["times"].as_u64().unwrap_or(1);
            for _ in 0..times {
                tick(ms).await;
            }
        }
        other => found.push(format!("{at}: an op this replay does not know: {other}")),
    }

    // The ordered timeline, member for member.
    let recorded = recorded_events(step);
    let mut mine: Vec<Value> = rig
        .timeline
        .take()
        .into_iter()
        .map(|e| rig.home.normalise(&e))
        .collect();
    // The first start of Steam, held on its own (quick 261230-bsh).
    let ran = |e: &Value| is_wine_start_of(e, "/SteamSetup.exe");
    let installed = mine.iter().any(ran) && step.result()["answer"]["status"] == "done";
    let starts = mine
        .iter()
        .filter(|e| is_wine_start_of(e, "/steam.exe"))
        .count();
    if installed
        && mine
            .last()
            .is_some_and(|e| is_wine_start_of(e, "/steam.exe"))
    {
        mine.pop();
    }
    if starts != usize::from(installed) || mine.iter().any(|e| is_wine_start_of(e, "/steam.exe")) {
        found.push(format!(
            "{at}: Steam was started {starts} time(s) after an installer that ran: {installed}"
        ));
    }
    if mine != recorded {
        found.push(format!(
            "{at}: the Rust did {} where the recording holds {}",
            Value::Array(mine),
            Value::Array(recorded)
        ));
    }

    // The row after the step.
    let store = &step.result()["bottleStore"];
    for key in ROW_KEYS {
        let held = rig.home.normalise(
            &locked(&rig.timeline.row)
                .get(key)
                .cloned()
                .unwrap_or(Value::Null),
        );
        if held != store[key] {
            found.push(format!(
                "{at}: the Steam bottle row's {key} is {held}, the recording holds {}",
                store[key]
            ));
        }
    }

    // The recorded installer had not finished: what this one installed is taken back.
    if installed && !expected_created.iter().any(|p| p.ends_with("/steam.exe")) {
        std::fs::remove_file(installed_steam_exe(rig, step)).expect("the installed steam.exe");
    }

    // The files the step created and removed.
    let after = list_files(rig.home.path());
    let created: BTreeSet<String> = after.difference(&before).cloned().collect();
    let removed: BTreeSet<String> = before.difference(&after).cloned().collect();
    if created != expected_created || removed != expected_removed {
        found.push(format!(
            "{at}: the step created {created:?} and removed {removed:?}, the recording holds {expected_created:?} and {expected_removed:?}"
        ));
    }

    // Every scripted answer was asked for, and none was asked for that the case did not script.
    {
        let script = locked(&rig.timeline.script);
        let left = script.bin_dir.len()
            + script.create.len()
            + script.downloads.len()
            + script.wine_checks.len()
            + script.osascript.len();
        if left != 0 {
            found.push(format!(
                "{at}: {left} scripted answer(s) were never asked for"
            ));
        }
        if !script.unscripted.is_empty() {
            found.push(format!(
                "{at}: asked for what the case did not script: {:?}",
                script.unscripted
            ));
        }
    }

    if rig.timeline.at_ms() != step.at_ms() {
        found.push(format!(
            "{at}: the step ended at {} ms, the recording holds {}",
            rig.timeline.at_ms(),
            step.at_ms()
        ));
    }
    found
}

/// Replays one case on its own paused current-thread runtime. `Ok` carries the ops replayed.
fn replay_case(case: &Case) -> Result<Vec<String>, Vec<String>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("build the paused runtime");
    runtime.block_on(async {
        let _clock = hold_clock();
        let mut rig = Rig::new(case);
        let mut ops = Vec::new();
        let mut found = Vec::new();
        for (index, step) in case.steps().iter().enumerate() {
            found.extend(replay_step(&case.id, index, step, &mut rig).await);
            ops.push(step.op().to_string());
        }
        if found.is_empty() {
            Ok(ops)
        } else {
            Err(found)
        }
    })
}

/// What is wrong with the listing of the replayed cases against the recorded ones: a recorded case that is not listed, a
/// listed case that is not recorded, a case listed twice.
fn listing_problems(recorded: &BTreeSet<String>, listed: &[&str]) -> Vec<String> {
    let listed_ids: BTreeSet<String> = listed.iter().map(|n| id_of(n)).collect();
    let mut problems = Vec::new();
    if listed_ids.len() != listed.len() {
        problems.push("REPLAYED names a case twice".to_string());
    }
    for id in recorded.difference(&listed_ids) {
        problems.push(format!("recorded case not in REPLAYED: {id}"));
    }
    for id in listed_ids.difference(recorded) {
        problems.push(format!("listed case the family does not record: {id}"));
    }
    problems
}

#[test]
fn every_recorded_case_is_replayed() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_provision family loads");
    assert!(
        cases.len() >= BOTTLED_PROVISION_FLOOR && manifest.floor >= BOTTLED_PROVISION_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {BOTTLED_PROVISION_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    let problems = listing_problems(&ids, REPLAYED);
    assert!(problems.is_empty(), "{problems:?}");
    let steps: usize = cases.iter().map(|c| c.steps().len()).sum();
    assert_eq!(steps, STEPS_TOTAL, "the recorded steps");
}

#[test]
fn the_bottled_provision_goldens_replay_through_the_rust_setup() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_provision family loads");
    let mut failures: Vec<String> = Vec::new();
    let mut differing: Vec<String> = Vec::new();
    let mut cases_replayed = 0;
    let mut steps = 0;
    for case in &cases {
        cases_replayed += 1;
        match replay_case(case) {
            Ok(ops) => steps += ops.len(),
            Err(found) => {
                steps += case.steps().len();
                differing.push(case.id.clone());
                // A documented delta is allowed to differ; any other difference is a failure.
                if !DELTAS.iter().any(|d| id_of(d) == case.id) {
                    failures.extend(found);
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    differing.sort_unstable();
    let mut table: Vec<String> = DELTAS.iter().map(|n| id_of(n)).collect();
    table.sort_unstable();
    assert_eq!(
        differing, table,
        "the cases that differ are exactly the documented deltas"
    );
    assert_eq!(
        cases_replayed,
        REPLAYED.len(),
        "every listed case was found"
    );
    assert_eq!(steps, STEPS_REPLAYED, "replayed steps");
    assert_eq!(
        steps, STEPS_TOTAL,
        "every recorded step of every case replays: none is skipped"
    );
    report(FAMILY, cases_replayed, manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {cases_replayed} of {} cases ({steps} steps, {} documented deltas)",
        cases.len(),
        DELTAS.len()
    ));
}

/// PD-03: the stale-win32 bottle is treated like any ready bottle. The setup finds CrossOver, writes the two identity rows
/// (the seeded row holds `provisioned: true`, which the setup leaves as it was: it writes no readiness flag, IN-10) and answers `done`: no `wineserver -k`,
/// reap, delete, create, fetch, Wine check or installer start, and the bottle's files are not touched.
#[test]
fn a_stale_win32_bottle_is_treated_like_any_ready_bottle_pd03() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| c.id == id_of("stale-win32-recreate"))
        .expect("the case is recorded");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("build the paused runtime");
    runtime.block_on(async {
        let _clock = hold_clock();
        let rig = Rig::new(&case);
        let step = &case.steps()[0];
        script_step(&rig, step, &recorded_files(step.files_created()));
        let files_before = list_files(rig.home.path());
        let answer = provision_with(&rig.session, &rig.bottled, ProvisionArgs::default())
            .await
            .to_json();
        settle().await;
        assert_eq!(answer, json!({ "status": "done" }));
        let events = rig.timeline.take();
        let words: Vec<String> = events
            .iter()
            .map(|e| match e["kind"].as_str().unwrap_or_default() {
                "row" => format!("row {}", e["detail"]["key"].as_str().unwrap_or_default()),
                other => other.to_string(),
            })
            .collect();
        assert_eq!(words, ["rust", "row bottleName", "row wineCrossoverBottle"]);
        assert_eq!(
            list_files(rig.home.path()),
            files_before,
            "no file of the bottle was touched"
        );
        let held = locked(&rig.timeline.row).get("provisioned").cloned();
        assert_eq!(
            held,
            Some(Value::Bool(true)),
            "the seeded flag is left as it was"
        );
    });
}

/// IN-10: the TypeScript wrote `provisioned: true` into the Steam bottle's row on the ready check and, when `steam.exe` was
/// there at the end, after the installer start; the Rust stores no readiness flag. With only those recorded `provisioned`
/// row events and the row's recorded `provisioned` value taken out, the two cases replay with no other difference, so every
/// other event, answer, file and row value is still held.
#[test]
fn the_ready_and_steam_exe_cases_replay_without_a_readiness_flag_in10() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    for name in [
        "ready-bottle-short-circuits",
        "steam-exe-present-sets-provisioned",
    ] {
        let mut case = cases
            .iter()
            .find(|c| c.id == id_of(name))
            .expect("the case is recorded")
            .clone();
        let mut removed = 0;
        for step in case.value["steps"].as_array_mut().expect("the steps") {
            if let Some(events) = step["result"]["events"].as_array_mut() {
                let before = events.len();
                events.retain(|e| {
                    !(e["kind"] == "row" && e["detail"]["key"] == json!("provisioned"))
                });
                removed += before - events.len();
            }
            if let Some(store) = step["result"]["bottleStore"].as_object_mut() {
                store.remove("provisioned");
            }
        }
        assert_eq!(
            removed, 1,
            "{name}: exactly the one recorded flag write is taken out"
        );
        let replayed = replay_case(&case);
        assert!(
            replayed.is_ok(),
            "{name}: only the flag differs from the recording: {replayed:?}"
        );
    }
}

/// The replay can fail: one step of a case, with its recording tampered with, is reported naming the case.
fn tampered(name: &str, edit: impl FnOnce(&mut Value)) -> Vec<String> {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let id = id_of(name);
    let mut case = cases
        .into_iter()
        .find(|c| c.id == id)
        .expect("the case is recorded");
    edit(&mut case.value);
    replay_case(&case).expect_err("a tampered recording must fail the replay")
}

#[test]
fn a_tampered_row_write_frame_wine_command_or_answer_fails_the_replay_naming_the_case() {
    const TRACER: &str = "provision-fresh-bottle";
    // A row write the setup never makes.
    let row = tampered(TRACER, |v| {
        v["steps"][0]["result"]["events"][1]["detail"]["key"] = json!("provisioned");
    });
    assert!(row.iter().all(|m| m.contains(&id_of(TRACER))), "{row:?}");
    assert!(row.iter().any(|m| m.contains("the Rust did")), "{row:?}");
    // A frame kind the fetch never sends.
    let frame = tampered(TRACER, |v| {
        v["steps"][0]["result"]["events"][4]["detail"]["args"][0]["kind"] = json!("steam-client");
    });
    assert!(
        frame.iter().any(|m| m.contains("the Rust did")),
        "{frame:?}"
    );
    // A start folder the installer is not started from.
    let folder = tampered(TRACER, |v| {
        let events = v["steps"][0]["result"]["events"]
            .as_array_mut()
            .expect("the events");
        let last = events.len() - 1;
        events[last]["detail"]["startFolder"] = json!("<HOME>/elsewhere");
    });
    assert!(
        folder.iter().any(|m| m.contains("the Rust did")),
        "{folder:?}"
    );
    // An answer status the setup does not give.
    let status = tampered("crossover-missing", |v| {
        v["steps"][0]["result"]["answer"] = json!({ "status": "done" });
    });
    assert!(
        status.iter().any(|m| m.contains("the setup answered")),
        "{status:?}"
    );
    // A refusal text the TypeScript did not give.
    let text = tampered("unsafe-name-refused", |v| {
        v["steps"][0]["result"]["answer"]["error"] = json!("Invalid bottle name");
    });
    assert!(
        text.iter().any(|m| m.contains("the setup answered")),
        "{text:?}"
    );
    // A time the step does not reach.
    let time = tampered(TRACER, |v| {
        v["steps"][0]["result"]["events"][1]["atMs"] = json!(3999);
    });
    assert!(time.iter().any(|m| m.contains("the Rust did")), "{time:?}");
    // A file the step did not create.
    let files = tampered("download-fails", |v| {
        v["steps"][0]["files"]["created"] = json!([]);
    });
    assert!(
        files.iter().any(|m| m.contains("the step created")),
        "{files:?}"
    );
}

/// A recorded case missing from [`REPLAYED`], or a listed one that is not recorded, fails the listing check.
#[test]
fn a_recorded_case_that_is_not_listed_is_not_silently_skipped() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    assert!(listing_problems(&ids, REPLAYED).is_empty());
    for (index, name) in REPLAYED.iter().enumerate() {
        let mut without: Vec<&str> = REPLAYED.to_vec();
        without.remove(index);
        let problems = listing_problems(&ids, &without);
        assert!(
            problems.iter().any(|p| p.contains(&id_of(name))),
            "{name} is the only listing of its case: {problems:?}"
        );
    }
    let mut extra: Vec<&str> = REPLAYED.to_vec();
    extra.push("a-case-nobody-recorded");
    assert!(!listing_problems(&ids, &extra).is_empty());
    let mut twice: Vec<&str> = REPLAYED.to_vec();
    twice.push(REPLAYED[0]);
    assert!(!listing_problems(&ids, &twice).is_empty());
}

/// `bottled_provision/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason that names PD-03 or IN-10.
#[test]
fn the_documented_bottled_provision_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("bottled_provision/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table: Vec<String> = DELTAS.iter().map(|n| id_of(n)).collect();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 80),
            "{case}: a delta carries its reason"
        );
    }
    assert!(
        deltas[&id_of("stale-win32-recreate")]
            .as_str()
            .is_some_and(|r| r.contains("PD-03")),
        "the stale-win32 delta names PD-03"
    );
    for name in [
        "ready-bottle-short-circuits",
        "steam-exe-present-sets-provisioned",
    ] {
        assert!(
            deltas[&id_of(name)]
                .as_str()
                .is_some_and(|r| r.contains("IN-10")),
            "the {name} delta names IN-10"
        );
    }
}

/// The installer URL the replay records is the one the setup fetches.
#[test]
fn the_recorded_download_url_is_the_one_the_setup_fetches() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let fresh = cases
        .iter()
        .find(|c| c.id == id_of("provision-fresh-bottle"))
        .expect("the tracer is recorded");
    let url = fresh.steps()[0].result()["events"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["kind"] == "download")
        .map(|e| e["detail"]["url"].clone())
        .expect("a download event");
    assert_eq!(url, json!(STEAM_SETUP_EXE_URL));
}
