//! Reset GameLib (98.2-24, D-08, ROADMAP 98.2 SC3): the guarded removal of GameLib's settings, then a restart.
//!
//! One body, [`reset_with`], removes exactly two things, the per-game settings folder (`GamesConfig/`) and `config.json`,
//! through the `gamelib-safety` guard, with the app folder as their trust root, the kind `app-data`, the census of every
//! installed game and the protected roots. Every other file in the app folder (sign-ins, stores, caches) is left alone.
//! A refused or failed removal sends `removalRefusedNotice` with kind `reset` and nothing restarts. After a removal the
//! sidecar's mirror is told to forget the settings documents (the shell's own copies are dropped by
//! `safety_dispatch`'s eviction), and about a second later the app restarts through the relaunch latch.
//!
//! Every path, the census, the protected-roots inputs, the restart and the renderer push come in through [`ResetEnv`], so
//! a test runs the whole body over a temporary directory. This file deletes nothing itself. No log line names a path or
//! a title.

use super::*;

use std::path::{Path, PathBuf};

use gamelib_app::uninstall::{Blocked, KnownInstall, Refusal, Removal, SafetyRequest, Target};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::global_settings_merged;
use gamelib_engine::ctx::EngineCtx;
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Item, Known, Outcome, RemoveReply, Reply};
use serde_json::{json, Value};

use crate::app_lifecycle::relaunch_latch;
use crate::native_router::{NativeCtx, SendPayload};
use crate::safety_dispatch::{census_all, titles_over};
use crate::safety_native::protected_roots_from;
use crate::settings_native::settings_barrier;
use crate::uninstall_native::{push_removal_refused, CensusProvider, InstalledStores};

/// The registrant the removal holds. The wait before the restart holds none: a relaunch owns teardown.
const REGISTRANT: &str = "app-reset";

/// How long after the removal the app restarts.
const RELAUNCH_DELAY: Duration = Duration::from_millis(1000);

/// How long the removal waits for the store writes the sidecar has queued.
const STORE_WRITES_WAIT: Duration = Duration::from_secs(2);

/// The notice reasons the guard does not produce itself.
const NO_ANSWER: &str = "rust-invoke-failed";
const BAD_REPLY: &str = "bad-reply";

// ---------------------------------------------------------------------------------------------
// The env
// ---------------------------------------------------------------------------------------------

/// The census a reset is checked against.
pub(crate) trait ResetCensus: Send + Sync {
    /// Every installed game; `None` when a store could not be read.
    fn known_installs(&self) -> Option<Vec<Known>>;
    /// The title of the game a census key names.
    fn title_of(&self, key: &str) -> Option<String>;
}

impl<T: CensusProvider> ResetCensus for T {
    fn known_installs(&self) -> Option<Vec<Known>> {
        let mut known = None;
        self.with_stores(&mut |stores| known = census_all(stores));
        known
    }

    fn title_of(&self, key: &str) -> Option<String> {
        let asked = [Known {
            key: key.to_string(),
            path: String::new(),
        }];
        let mut title = None;
        self.with_stores(&mut |stores| {
            title = titles_over(stores, &asked)
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_string);
        });
        title
    }
}

/// What a reset calls in the rest of the shell. Production is [`ProdShell`].
pub(crate) trait ResetShell: Send + Sync {
    /// `safety_check_removal`.
    fn check_removal(&self, args: &[Value]) -> Result<Value, String>;
    /// `safety_remove_tree`, with its pause and eviction.
    fn remove_tree(&self, args: &[Value]) -> Result<Value, String>;
    /// Waits, bounded, for the store writes the sidecar has queued.
    fn settle_store_writes(&self);
    /// Sends one frame to the sidecar, if there is one.
    fn send_sidecar(&self, channel: &str, args: Vec<Value>);
}

/// Everything a reset reads and every way it answers.
pub(crate) struct ResetEnv {
    /// The app folder: the trust root of both targets, and a protected root.
    pub(crate) app_folder: PathBuf,
    /// The folder of the per-game settings, the first target.
    pub(crate) games_config_dir: PathBuf,
    /// The global settings document, the second target.
    pub(crate) config_path: PathBuf,
    /// The user's home, a protected root with its Desktop, Documents, Downloads and Applications.
    pub(crate) user_home: PathBuf,
    /// The global settings the protected roots read (the default install folder and the shared Wine prefix).
    pub(crate) settings: Option<Value>,
    /// The census source.
    pub(crate) census: Arc<dyn ResetCensus>,
    /// The guard and the sidecar.
    pub(crate) shell: Arc<dyn ResetShell>,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// Restarts the app; called once, after a removal.
    pub(crate) relaunch: Box<dyn FnOnce() + Send>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

// ---------------------------------------------------------------------------------------------
// The removal
// ---------------------------------------------------------------------------------------------

/// The guard request: the two targets built from the env's paths only, never from anything on disk.
fn reset_request(env: &ResetEnv) -> SafetyRequest {
    let trust_root = env.app_folder.to_string_lossy().into_owned();
    let app_data = |id: &'static str, path: &Path| Target {
        id,
        path: path.to_string_lossy().into_owned(),
        kind: "app-data",
        trust_root: Some(trust_root.clone()),
    };
    SafetyRequest {
        targets: vec![
            app_data("games-config", &env.games_config_dir),
            app_data("config", &env.config_path),
        ],
        known_installs: env.census.known_installs().map(|known| {
            known
                .into_iter()
                .map(|install| KnownInstall {
                    key: install.key,
                    path: install.path,
                })
                .collect()
        }),
        self_key: None,
        protected_roots: protected_roots_from(
            &env.user_home,
            &env.app_folder,
            env.settings.as_ref(),
        ),
    }
}

/// The objection of a call that did not answer or answered something unreadable.
fn objection(reason: &str) -> Blocked {
    Blocked {
        reason: Some(reason.to_string()),
        other_key: None,
    }
}

/// The first item that is not `yes`; no reason at all when every item is.
fn blocked(items: &[Item]) -> Blocked {
    let item = items.iter().find(|item| item.verdict != Tri::Yes);
    Blocked {
        reason: item.and_then(|item| {
            serde_json::to_value(item.reason)
                .ok()
                .and_then(|word| word.as_str().map(str::to_string))
        }),
        other_key: item.and_then(|item| item.other_key.clone()),
    }
}

/// A reply is trusted only when it answers what was asked: one item per target in order, and an overall that is the fold
/// of its items.
fn answers(request: &SafetyRequest, overall: Tri, items: &[Item]) -> bool {
    items.len() == request.targets.len()
        && request
            .targets
            .iter()
            .zip(items)
            .all(|(target, item)| target.id == item.id)
        && items
            .iter()
            .fold(Tri::Yes, |acc, item| acc.and(item.verdict))
            == overall
}

/// Check first, then delete only on an overall `yes`. A check that does not answer refuses; a removal that does not
/// answer has failed, because what it deleted is unknown.
fn guarded_remove(shell: &dyn ResetShell, request: &SafetyRequest) -> Removal {
    let args = [json!(request)];
    let Ok(reply) = shell.check_removal(&args) else {
        return Removal::Refused(objection(NO_ANSWER));
    };
    match serde_json::from_value::<Reply>(reply) {
        Ok(reply) if answers(request, reply.overall, &reply.items) => {
            if reply.overall != Tri::Yes {
                return Removal::Refused(blocked(&reply.items));
            }
        }
        _ => return Removal::Refused(objection(BAD_REPLY)),
    }
    let Ok(reply) = shell.remove_tree(&args) else {
        return Removal::Failed(objection(NO_ANSWER));
    };
    match serde_json::from_value::<RemoveReply>(reply) {
        Ok(reply) if answers(request, reply.overall, &reply.items) => {
            match (reply.outcome, reply.overall) {
                (Outcome::Removed, Tri::Yes) => Removal::Removed,
                (Outcome::Refused, Tri::No | Tri::Unknown) => {
                    Removal::Refused(blocked(&reply.items))
                }
                (Outcome::Failed, _) => Removal::Failed(blocked(&reply.items)),
                // An outcome that disagrees with its own verdicts.
                _ => Removal::Failed(objection(BAD_REPLY)),
            }
        }
        _ => Removal::Failed(objection(BAD_REPLY)),
    }
}

/// The mirror's store names of the settings documents: the global one, and one per file in the per-game folder.
fn settings_documents(games_config_dir: &Path) -> Vec<String> {
    let mut games: Vec<String> = std::fs::read_dir(games_config_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some(format!("GamesConfig/{}", name.strip_suffix(".json")?))
        })
        .collect();
    games.sort();
    let mut documents = vec!["settings/global".to_string()];
    documents.append(&mut games);
    documents
}

/// Sends the notice of a removal that did not happen, or did not finish.
fn push_reset_refusal(env: &ResetEnv, outcome: &'static str, blocked: Blocked) {
    let other_title = blocked
        .other_key
        .as_deref()
        .and_then(|key| env.census.title_of(key))
        .filter(|title| !title.is_empty());
    push_removal_refused(
        env.emitter.as_ref(),
        &Refusal {
            kind: "reset",
            outcome,
            reason: blocked.reason.unwrap_or_else(|| BAD_REPLY.to_string()),
            title: None,
            app_name: None,
            runner: None,
            other_title,
        },
    );
}

/// The removal, under a registrant held until it returns. `true` when both targets are gone.
fn remove_settings(env: &ResetEnv) -> bool {
    let _held = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return false;
    }
    // The sidecar's queued settings writes land first, so the documents listed here are the ones removed.
    env.shell.settle_store_writes();
    let documents = settings_documents(&env.games_config_dir);
    match guarded_remove(env.shell.as_ref(), &reset_request(env)) {
        Removal::Removed => {
            // The shell's copies went with the removal's eviction. The sidecar's mirror still holds its own and would go
            // on serving them, so it is told to forget each one. Their revs restart at 1, hence `dropped`.
            for store in documents {
                env.shell.send_sidecar(
                    STORE_MIRROR_EVENT_CHANNEL,
                    vec![json!({ "store": store, "rev": 0, "op": "dropped" })],
                );
            }
            true
        }
        Removal::Refused(blocked) => {
            push_reset_refusal(env, "refused", blocked);
            false
        }
        Removal::Failed(blocked) => {
            push_reset_refusal(env, "failed", blocked);
            false
        }
    }
}

/// One reset over `env`. It blocks, so it runs on a plain thread of its own: the removal, then, after a removal only, the
/// wait and the restart.
pub(crate) fn reset_with(env: ResetEnv) {
    if !remove_settings(&env) {
        return;
    }
    // No registrant here: an exit asked for during the wait is not held up by it.
    thread::sleep(RELAUNCH_DELAY);
    (env.relaunch)();
}

// ---------------------------------------------------------------------------------------------
// The renderer channel
// ---------------------------------------------------------------------------------------------

/// Validate the args of a `resetHeroic` send: none.
pub(crate) fn parse_reset(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::Reset)
    } else {
        Err("too_big")
    }
}

// ---------------------------------------------------------------------------------------------
// The running app
// ---------------------------------------------------------------------------------------------

struct ProdShell {
    engine: Arc<EngineCtx>,
}

impl ResetShell for ProdShell {
    fn check_removal(&self, args: &[Value]) -> Result<Value, String> {
        crate::safety_dispatch::rpc_safety_check_removal(args)
    }

    fn remove_tree(&self, args: &[Value]) -> Result<Value, String> {
        crate::safety_dispatch::rpc_safety_remove_tree(args)
    }

    fn settle_store_writes(&self) {
        let _ = crate::store_dispatch::wait_idle(STORE_WRITES_WAIT);
    }

    fn send_sidecar(&self, channel: &str, args: Vec<Value>) {
        if let Some(ui) = &self.engine.ui {
            ui.send_to_sidecar(channel, args);
        }
    }
}

/// The env over the running app.
fn production_env(engine: Arc<EngineCtx>, native: &NativeCtx) -> ResetEnv {
    let app_folder = engine.paths.app_folder.clone();
    let facts = crate::settings_native::boot_facts();
    let host = Arc::clone(&native.host);
    ResetEnv {
        games_config_dir: app_folder.join("GamesConfig"),
        config_path: app_folder.join("config.json"),
        user_home: engine.paths.user_home.clone(),
        settings: Some(Value::Object(global_settings_merged(&engine, &facts))),
        census: Arc::new(InstalledStores),
        emitter: Arc::clone(&engine.emitter),
        shell: Arc::new(ProdShell { engine }),
        relaunch: Box::new(move || {
            if app_shell_native::run_relaunch_app(&host, relaunch_latch()).is_err() {
                shell_log("reset: the app could not be restarted");
            }
        }),
        shutdown: gamelib_core::shutdown::global().clone(),
        app_folder,
    }
}

/// [`reset_with`] over the running app. Returns at once; the work runs on one plain thread, which first waits for the
/// settings writes sent before it.
pub(crate) fn reset_in_process(native: Arc<NativeCtx>) -> Result<(), String> {
    let engine = engine_dispatch::engine_ctx()
        .cloned()
        .ok_or_else(|| "reset:not-ready".to_string())?;
    thread::Builder::new()
        .name("app-reset".to_string())
        .spawn(move || {
            if tauri::async_runtime::block_on(settings_barrier(&native)).is_err() {
                shell_log("reset: the app is closing, nothing was removed");
                return;
            }
            reset_with(production_env(engine, &native));
        })
        .map(drop)
        .map_err(|_| "could not start the reset thread".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::safety_dispatch::tests::{five_stores, Stores};
    use crate::safety_dispatch::CensusStores;
    use gamelib_core::clock::SystemClock;
    use gamelib_engine::config::read_stored_game_config;
    use gamelib_engine::ctx::{EnginePaths, Platform as EnginePlatform};
    use gamelib_store::host::Origin;
    use gamelib_store::ops::Op;
    use gamelib_testutil::FakeHome;
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::Mutex;
    use std::time::Instant;

    /// The fewest goldens a replay may run over.
    const GOLDEN_FLOOR: usize = 16;

    #[derive(Default)]
    struct Frames(Mutex<Vec<(String, Value)>>);

    impl FrontendEmitter for Frames {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            let payload = args.into_iter().next().unwrap_or(Value::Null);
            self.0.lock().unwrap().push((channel.to_string(), payload));
        }
    }

    struct FixedCensus {
        known: Option<Vec<Known>>,
        titles: BTreeMap<String, String>,
    }

    impl ResetCensus for FixedCensus {
        fn known_installs(&self) -> Option<Vec<Known>> {
            self.known.clone()
        }

        fn title_of(&self, key: &str) -> Option<String> {
            self.titles.get(key).cloned()
        }
    }

    /// What the guard answers: the real one, or a golden's two replies.
    enum Guard {
        Real,
        Scripted { check: Value, remove: Value },
    }

    struct TestShell {
        guard: Guard,
        calls: Mutex<Vec<(&'static str, Value)>>,
        sidecar: Mutex<Vec<(String, Value)>>,
        shutdown: Shutdown,
        held_during_removal: Mutex<Vec<&'static str>>,
    }

    impl TestShell {
        fn new(guard: Guard) -> Arc<TestShell> {
            Arc::new(TestShell {
                guard,
                calls: Mutex::new(Vec::new()),
                sidecar: Mutex::new(Vec::new()),
                shutdown: Shutdown::new(),
                held_during_removal: Mutex::new(Vec::new()),
            })
        }

        fn scripted(record: &Value) -> Result<Value, String> {
            match record.get("reply") {
                Some(reply) => Ok(reply.clone()),
                None => Err("fake rustInvoke rejected".to_string()),
            }
        }
    }

    impl ResetShell for TestShell {
        fn check_removal(&self, args: &[Value]) -> Result<Value, String> {
            self.calls.lock().unwrap().push(("check", args[0].clone()));
            match &self.guard {
                Guard::Real => crate::safety_dispatch::rpc_safety_check_removal(args),
                Guard::Scripted { check, .. } => TestShell::scripted(check),
            }
        }

        fn remove_tree(&self, args: &[Value]) -> Result<Value, String> {
            self.calls.lock().unwrap().push(("remove", args[0].clone()));
            *self.held_during_removal.lock().unwrap() = self.shutdown.drain(Duration::ZERO);
            match &self.guard {
                Guard::Real => crate::safety_dispatch::rpc_safety_remove_tree(args),
                Guard::Scripted { remove, .. } => TestShell::scripted(remove),
            }
        }

        fn settle_store_writes(&self) {}

        fn send_sidecar(&self, channel: &str, args: Vec<Value>) {
            self.sidecar
                .lock()
                .unwrap()
                .push((channel.to_string(), args[0].clone()));
        }
    }

    /// One temporary profile laid out as a real one: the app folder is not an ancestor of the home folder.
    struct Rig {
        home: FakeHome,
        shell: Arc<TestShell>,
        frames: Arc<Frames>,
        restarts: Arc<Mutex<Vec<Vec<&'static str>>>>,
    }

    impl Rig {
        fn new(guard: Guard) -> Rig {
            Rig {
                home: FakeHome::new("gamelib-reset-"),
                shell: TestShell::new(guard),
                frames: Arc::default(),
                restarts: Arc::default(),
            }
        }

        fn root(&self) -> &Path {
            self.home.root()
        }

        fn app(&self) -> PathBuf {
            self.root().join("app")
        }

        fn env(&self, settings: Value, census: Arc<dyn ResetCensus>) -> ResetEnv {
            let restarts = Arc::clone(&self.restarts);
            let shutdown = self.shell.shutdown.clone();
            let env = ResetEnv {
                app_folder: self.app(),
                games_config_dir: self.app().join("GamesConfig"),
                config_path: self.app().join("config.json"),
                user_home: self.root().join("home"),
                settings: Some(settings),
                census,
                shell: Arc::clone(&self.shell) as Arc<dyn ResetShell>,
                emitter: Arc::clone(&self.frames) as Arc<dyn FrontendEmitter>,
                relaunch: Box::new(move || {
                    let held = shutdown.drain(Duration::ZERO);
                    restarts.lock().unwrap().push(held);
                }),
                shutdown: self.shell.shutdown.clone(),
            };
            self.assert_contained(&env);
            env
        }

        /// Nothing outside the temporary directory is ever a target or a root this test would act on.
        fn assert_contained(&self, env: &ResetEnv) {
            let request = reset_request(env);
            assert_eq!(request.targets.len(), 2);
            for target in &request.targets {
                assert!(
                    Path::new(&target.path).starts_with(self.root()),
                    "a removal target is outside the temporary directory"
                );
                assert!(Path::new(target.trust_root.as_ref().unwrap()).starts_with(self.root()));
            }
            assert!(!request.protected_roots.is_empty());
            for root in &request.protected_roots {
                assert!(
                    Path::new(root).starts_with(self.root()),
                    "a protected root is outside the temporary directory"
                );
            }
        }

        fn write(&self, relative: &str, body: &str) -> PathBuf {
            let path = self.app().join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, body).unwrap();
            path
        }

        fn pushed(&self) -> Vec<(String, Value)> {
            self.frames.0.lock().unwrap().clone()
        }

        fn restarts(&self) -> usize {
            self.restarts.lock().unwrap().len()
        }
    }

    fn no_installs() -> Arc<dyn ResetCensus> {
        Arc::new(FixedCensus {
            known: Some(Vec::new()),
            titles: BTreeMap::new(),
        })
    }

    /// Every string in `value` with `{root}` replaced.
    fn rooted(value: &Value, root: &str) -> Value {
        match value {
            Value::String(text) => Value::String(text.replace("{root}", root)),
            Value::Array(items) => items.iter().map(|item| rooted(item, root)).collect(),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| (key.clone(), rooted(item, root)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// Every string in `value` with `\` as `/`: the goldens hold `/`-separated paths.
    fn slashed(value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(text.replace('\\', "/")),
            Value::Array(items) => items.iter().map(slashed).collect(),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| (key.clone(), slashed(item)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn goldens() -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/reset");
        let mut out: Vec<(String, Value)> = fs::read_dir(&dir)
            .expect("the reset goldens")
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.file_name().is_some_and(|n| n != "MANIFEST.json"))
            .map(|path| {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                let golden = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                (name, golden)
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        let manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("MANIFEST.json")).unwrap()).unwrap();
        assert_eq!(manifest["count"].as_u64(), Some(out.len() as u64));
        assert!(out.len() >= GOLDEN_FLOOR, "{} goldens", out.len());
        out
    }

    #[test]
    fn every_reset_golden_replays() {
        let mut restarted = 0;
        for (name, golden) in goldens() {
            assert_eq!(golden["kind"], "reset", "{name}");
            let rig = Rig::new(Guard::Scripted {
                check: golden["check"].clone(),
                remove: golden["remove"].clone(),
            });
            let root = rig.root().to_string_lossy().replace('\\', "/");
            let golden = rooted(&golden, &root);
            let census = FixedCensus {
                known: serde_json::from_value(golden["knownInstalls"].clone()).unwrap(),
                titles: serde_json::from_value(golden["titles"].clone()).unwrap(),
            };
            reset_with(rig.env(golden["settings"].clone(), Arc::new(census)));

            let result = &golden["result"];
            let calls: Vec<Value> = rig
                .shell
                .calls
                .lock()
                .unwrap()
                .iter()
                .map(|(op, request)| json!({ "op": op, "request": slashed(request) }))
                .collect();
            assert_eq!(Value::Array(calls), result["calls"], "{name}: the guard");
            let notices: Vec<Value> = rig
                .pushed()
                .into_iter()
                .map(|(channel, payload)| {
                    assert_eq!(channel, "removalRefusedNotice", "{name}");
                    payload
                })
                .collect();
            let expected: Vec<Value> = match &result["notice"] {
                Value::Null => Vec::new(),
                notice => vec![notice.clone()],
            };
            assert_eq!(notices, expected, "{name}: the notice");
            assert_eq!(
                !rig.shell.sidecar.lock().unwrap().is_empty(),
                result["settingsDropped"].as_bool().unwrap(),
                "{name}: the settings drop"
            );
            let scheduled = !result["relaunch"].is_null();
            assert_eq!(
                rig.restarts(),
                usize::from(scheduled),
                "{name}: the restart"
            );
            if scheduled {
                restarted += 1;
                assert_eq!(
                    result["relaunch"]["delayMs"].as_u64(),
                    Some(RELAUNCH_DELAY.as_millis() as u64)
                );
            }
        }
        assert!(restarted >= 1, "no golden restarted");
    }

    #[test]
    fn a_reset_removes_only_the_settings_and_restarts_once_after_about_a_second() {
        let rig = Rig::new(Guard::Real);
        let config = rig.write("config.json", r#"{"version":"v2"}"#);
        let games = rig.app().join("GamesConfig");
        rig.write("GamesConfig/480.json", "{}");
        rig.write("GamesConfig/l1.json", "{}");
        let survivors: Vec<PathBuf> = [
            "config.json.bak",
            "GamesConfig.old/480.json",
            "store/config.json",
            "store_cache/library.json",
            "fixes/480.json",
            "tools/wine/bin",
            "sideload_apps/library.json",
        ]
        .iter()
        .map(|name| rig.write(name, "keep"))
        .collect();

        let started = Instant::now();
        reset_with(rig.env(json!({}), no_installs()));

        assert!(started.elapsed() >= RELAUNCH_DELAY);
        assert!(!config.exists());
        assert!(!games.exists());
        for survivor in &survivors {
            assert_eq!(fs::read_to_string(survivor).unwrap(), "keep");
        }
        assert!(rig.pushed().is_empty());
        // The removal held the registrant; the wait and the restart held none.
        assert_eq!(*rig.shell.held_during_removal.lock().unwrap(), [REGISTRANT]);
        assert_eq!(*rig.restarts.lock().unwrap(), vec![Vec::<&str>::new()]);
        assert!(rig.shell.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn a_refused_reset_removes_nothing_and_does_not_restart() {
        let rig = Rig::new(Guard::Real);
        let config = rig.write("config.json", r#"{"version":"v2"}"#);
        let game = rig.write("GamesConfig/installed-here/game.bin", "keep");
        let census = FixedCensus {
            known: Some(vec![Known {
                key: "gog:g1".to_string(),
                path: game.parent().unwrap().to_string_lossy().into_owned(),
            }]),
            titles: BTreeMap::from([("gog:g1".to_string(), "GOG One".to_string())]),
        };

        reset_with(rig.env(json!({}), Arc::new(census)));

        assert!(config.is_file());
        assert!(game.is_file());
        assert_eq!(
            rig.pushed(),
            vec![(
                "removalRefusedNotice".to_string(),
                json!({ "kind": "reset", "outcome": "refused", "reason": "nested-known-install",
                        "otherTitle": "GOG One" })
            )]
        );
        assert!(rig.shell.sidecar.lock().unwrap().is_empty());
        assert_eq!(rig.restarts(), 0);
        assert!(rig.shell.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn a_reset_asked_for_after_exit_began_removes_nothing() {
        let rig = Rig::new(Guard::Real);
        let config = rig.write("config.json", "{}");
        let env = rig.env(json!({}), no_installs());
        rig.shell.shutdown.token().cancel();

        reset_with(env);

        assert!(config.is_file());
        assert!(rig.shell.calls.lock().unwrap().is_empty());
        assert_eq!(rig.restarts(), 0);
    }

    /// Research A3. The guard is the real one, so the eviction is the process-wide store host's: after the removal a
    /// settings read in Rust misses, an open copy serves and writes nothing, and the sidecar is told to drop its cell of
    /// every removed document (`settingsDocs.test.ts` holds what those frames do to the mirror).
    #[test]
    fn after_a_reset_the_settings_read_as_missing_and_the_mirror_is_told_to_drop_them() {
        let rig = Rig::new(Guard::Real);
        let config = rig.write(
            "config.json",
            r#"{"defaultSettings":{"maxSharpness":1},"version":"v2"}"#,
        );
        let game = rig.write(
            "GamesConfig/480.json",
            r#"{"480":{"maxSharpness":1},"version":"v2","explicit":true}"#,
        );
        let host = Arc::clone(store_boot::host());
        let engine = EngineCtx::new(
            Arc::clone(&host),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: rig.app(),
                user_data: rig.app(),
                tools_path: rig.root().join("tools"),
                user_home: rig.root().join("home"),
                temp: rig.root().join("temp"),
            },
            Shutdown::new(),
        );
        assert!(read_stored_game_config(&engine, "480").is_some());
        let open_global = host.open_doc("settings/global", config.clone()).unwrap();
        let open_game = host.open_doc("GamesConfig/480", game.clone()).unwrap();
        assert!(open_global.get("defaultSettings").is_some());

        reset_with(rig.env(json!({}), no_installs()));

        assert!(read_stored_game_config(&engine, "480").is_none());
        assert!(open_global.get("defaultSettings").is_none());
        assert!(open_game.get("480").is_none());
        // Neither open copy can write the deleted document back.
        for open in [&open_global, &open_game] {
            assert!(open
                .apply(Op::Replace(Default::default()), Origin::Rust)
                .is_err());
        }
        assert!(!config.exists() && !game.exists());
        let dropped = |store: &str| {
            (
                STORE_MIRROR_EVENT_CHANNEL.to_string(),
                json!({ "store": store, "rev": 0, "op": "dropped" }),
            )
        };
        assert_eq!(
            *rig.shell.sidecar.lock().unwrap(),
            vec![dropped("settings/global"), dropped("GamesConfig/480")]
        );
    }

    /// The census the running app uses, over the five fixture stores.
    struct FixtureStores(Stores);

    impl CensusProvider for FixtureStores {
        fn with_stores(&self, f: &mut dyn FnMut(&CensusStores<'_>)) {
            f(&self.0.borrowed());
        }
    }

    #[test]
    fn the_census_of_a_reset_is_every_installed_game_with_its_title() {
        let home = FakeHome::new("gamelib-reset-census-");
        let stores = FixtureStores(five_stores(&home, "/games/gog/g1", "/games/side/s1/run"));
        let census: &dyn ResetCensus = &stores;

        let mut keys: Vec<String> = census
            .known_installs()
            .expect("every store can be read")
            .into_iter()
            .map(|known| known.key)
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "gog:g1",
                "legendary:l1",
                "nile:n1",
                "sideload:s1",
                "steam:440"
            ]
        );
        assert_eq!(census.title_of("gog:g1").as_deref(), Some("GOG One"));
        assert_eq!(census.title_of("elsewhere:x"), None);
    }
}
