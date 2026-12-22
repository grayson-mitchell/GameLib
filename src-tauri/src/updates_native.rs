//! The production Rust update check and auto-update (98.2-21, ROADMAP 98.2 SC2): `gamelib_app::updates` over the shell's
//! ports.
//!
//! One body, [`check_updates_with`]: the settings barrier, then the whole check on a plain thread (the store list ops and
//! the queue drive the runtime themselves) holding a `Shutdown` registrant until it returns; once exit has begun nothing
//! more is queued. Every call into the rest of the shell goes through [`UpdateShell`], so a test reaches no store.
//! [`check_updates_in_process`] is the body over the running app.
//!
//! Each store's list is the shell's own `rustInvoke` body, called in process. An update is queued as the TypeScript
//! queued it: the `updateGame` element with `unattended: true`, through the `downloads_enqueue` arm. A read that fails
//! for a game queues nothing for it: the check never guesses that a game does not ignore updates.
//!
//! The auto-update attempt map ([`Attempts`]) is this module's: the check records each unattended Steam update it queued,
//! and an attended one ([`clear_attempt`]) drops the record.

use super::*;

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use gamelib_app::uninstall::Runner;
use gamelib_app::updates::{check_updates, Level as LineLevel, Line, Scope, UpdatePorts};
use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element;
use gamelib_engine::config::global_settings_merged;
use gamelib_engine::jsutil::js_truthy;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::game_native::{is_game_available_with, ProdReads, RunnerReads};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::{boot_facts, get_game_settings, settings_barrier};

/// The registrant one check holds from before its thread starts until the body returns.
const REGISTRANT: &str = "app-update-check";

/// What a check answers once exit has begun: none starts then.
const SHUTTING_DOWN: &str = "checkGameUpdates:shutting-down";

/// What a check calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls.
pub(crate) trait UpdateShell: Send + Sync {
    /// The global `autoUpdateGames` setting.
    fn auto_update_games(&self) -> Result<bool, String>;
    /// One store's update-list op, answering its reply.
    fn run_list_op(&self, op: &'static str) -> Result<Value, String>;
    /// `steaminstall_detect_updates`.
    fn detect_steam_updates(&self) -> Result<Value, String>;
    /// `getGameSettings`; `null` when they could not be read.
    fn game_settings(&self, runner: &'static str, app_id: &str) -> Result<Value, String>;
    /// The runner's library entry, `{}` for a title it lacks.
    fn game_info(&self, runner: &'static str, app_id: &str) -> Result<Value, String>;
    /// `isGameAvailable`.
    fn game_available(&self, runner: &'static str, app_id: &str) -> Result<bool, String>;
    /// The download queue's `{ elements, finished, state }`.
    fn queue_information(&self) -> Result<Value, String>;
    /// Hands one queue element to the download manager.
    fn enqueue(&self, element: Value) -> Result<(), String>;
    fn now_ms(&self) -> u64;
    fn log(&self, level: Level, prefix: Prefix, line: &str);
}

/// The shell's own bodies.
struct ProdShell {
    native: Arc<NativeCtx>,
}

impl UpdateShell for ProdShell {
    fn auto_update_games(&self) -> Result<bool, String> {
        let engine = engine_dispatch::engine_ctx().ok_or("not-ready")?;
        let settings = global_settings_merged(engine, &boot_facts());
        Ok(settings.get("autoUpdateGames").is_some_and(js_truthy))
    }

    fn run_list_op(&self, op: &'static str) -> Result<Value, String> {
        match op {
            "gog_list_updateable" => gog_dispatch::rpc_gog_op(op, &[]),
            "legendary_list_updateable" => legendary_dispatch::rpc_legendary_op(op, &[]),
            "nile_list_updates" => nile_dispatch::rpc_nile_op(op, &[]),
            _ => Err(format!("checkGameUpdates: no list op {op}")),
        }
    }

    fn detect_steam_updates(&self) -> Result<Value, String> {
        steaminstall_dispatch::rpc_steaminstall_detect_updates(&[json!({})])
    }

    fn game_settings(&self, runner: &'static str, app_id: &str) -> Result<Value, String> {
        let args = vec![json!(app_id), json!(runner)];
        tauri::async_runtime::block_on(get_game_settings(Arc::clone(&self.native), args))
    }

    fn game_info(&self, runner: &'static str, app_id: &str) -> Result<Value, String> {
        let entry = tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_id))?;
        Ok(entry.unwrap_or_else(|| json!({})))
    }

    fn game_available(&self, runner: &'static str, app_id: &str) -> Result<bool, String> {
        tauri::async_runtime::block_on(is_game_available_with(&ProdReads, runner, app_id))
    }

    fn queue_information(&self) -> Result<Value, String> {
        downloads_dispatch::rpc_downloads_info(&[])
    }

    fn enqueue(&self, element: Value) -> Result<(), String> {
        downloads_dispatch::rpc_downloads_enqueue(std::slice::from_ref(&element)).map(|_| ())
    }

    fn now_ms(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64)
    }

    fn log(&self, level: Level, prefix: Prefix, line: &str) {
        gamelib_log::log(prefix, level, line);
    }
}

/// Recorded when the attempt had no known target build: it matches any target until cleared.
const ANY_BUILD: &str = "*";

/// The Steam apps an unattended update was queued for this session, each with the target build it was queued for. A
/// queued update that fails leaves the game stale; without this the next check would queue the same build again. Process
/// memory only, never persisted: a restart tries again.
#[derive(Default)]
pub(crate) struct Attempts {
    by_app: Mutex<HashMap<String, String>>,
}

impl Attempts {
    /// Records an unattended update of `app_id` for `target_build`.
    pub(crate) fn note(&self, app_id: &str, target_build: Option<&str>) {
        let build = target_build.unwrap_or(ANY_BUILD);
        self.locked().insert(app_id.to_string(), build.to_string());
    }

    /// Drops the record of `app_id`.
    pub(crate) fn clear(&self, app_id: &str) {
        self.locked().remove(app_id);
    }

    /// Whether an unattended update of `app_id` was already queued for `target_build`.
    pub(crate) fn was_attempted(&self, app_id: &str, target_build: Option<&str>) -> bool {
        self.locked()
            .get(app_id)
            .is_some_and(|build| build == ANY_BUILD || Some(build.as_str()) == target_build)
    }

    fn locked(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.by_app.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The running app's attempt map.
pub(crate) fn session_attempts() -> Arc<Attempts> {
    static ATTEMPTS: OnceLock<Arc<Attempts>> = OnceLock::new();
    Arc::clone(ATTEMPTS.get_or_init(Arc::default))
}

/// An attended update of a Steam app re-arms its auto-update.
pub(crate) fn clear_attempt(app_id: &str) {
    session_attempts().clear(app_id);
}

/// What a check runs over.
pub(crate) struct UpdateEnv {
    /// Every call into the shell.
    pub(crate) shell: Arc<dyn UpdateShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
    /// The auto-update attempt map: [`session_attempts`] in the app.
    pub(crate) attempts: Arc<Attempts>,
}

/// `UpdatePorts` over the shell.
struct ProdPorts<'a> {
    shell: &'a dyn UpdateShell,
    shutdown: &'a Shutdown,
    attempts: &'a Attempts,
}

fn log_prefix(scope: Scope) -> Prefix {
    match scope {
        Scope::General => Prefix::General,
        Scope::Backend => Prefix::Backend,
        Scope::Store(Runner::Legendary) => Prefix::Legendary,
        Scope::Store(Runner::Gog) => Prefix::Gog,
        Scope::Store(Runner::Nile) => Prefix::Nile,
        Scope::Store(Runner::Sideload) => Prefix::Sideload,
        Scope::Store(Runner::Steam) => Prefix::Steam,
    }
}

impl UpdatePorts for ProdPorts<'_> {
    fn auto_update_games(&self) -> bool {
        self.shell.auto_update_games().unwrap_or_else(|error| {
            let line = format!(
                "checkGameUpdates: the settings could not be read, auto-update skipped ({error})"
            );
            self.shell.log(Level::Warning, Prefix::Backend, &line);
            false
        })
    }

    fn list_updateable(&self, runner: Runner) -> Result<Value, String> {
        let op = match runner {
            Runner::Gog => "gog_list_updateable",
            Runner::Legendary => "legendary_list_updateable",
            Runner::Nile => "nile_list_updates",
            Runner::Sideload | Runner::Steam => {
                return Err("checkGameUpdates: the store has no update list".to_string())
            }
        };
        self.shell.run_list_op(op)
    }

    fn detect_steam_updates(&self) -> Result<Value, String> {
        self.shell.detect_steam_updates()
    }

    fn auto_update_attempted(&self, app_id: &str, target_build: Option<&str>) -> bool {
        self.attempts.was_attempted(app_id, target_build)
    }

    fn note_auto_update_attempt(&self, app_id: &str, target_build: Option<&str>) {
        self.attempts.note(app_id, target_build);
    }

    fn ignores_updates(&self, runner: Runner, app_id: &str) -> Result<bool, String> {
        let settings = self.shell.game_settings(runner.as_str(), app_id)?;
        if settings.is_null() {
            return Err("the game settings could not be read".to_string());
        }
        Ok(settings.get("ignoreGameUpdates").is_some_and(js_truthy))
    }

    fn game_info(&self, runner: Runner, app_id: &str) -> Result<Value, String> {
        self.shell.game_info(runner.as_str(), app_id)
    }

    fn is_available(&self, runner: Runner, app_id: &str) -> Result<bool, String> {
        self.shell.game_available(runner.as_str(), app_id)
    }

    fn is_queued(&self, runner: Runner, app_id: &str) -> Result<bool, String> {
        let information = self.shell.queue_information()?;
        let elements = information
            .get("elements")
            .and_then(Value::as_array)
            .ok_or("the download queue answered no elements")?;
        Ok(elements.iter().any(|held| {
            held["params"]["appName"] == app_id && held["params"]["runner"] == runner.as_str()
        }))
    }

    fn enqueue(&self, app_id: &str, game_info: &Value) -> Result<(), String> {
        let info = Json::from(game_info.clone());
        let element = element::build_update_element(&info, app_id, true, self.shell.now_ms());
        self.shell.enqueue(element.to_value())
    }

    fn stopped(&self) -> bool {
        self.shutdown.token().is_cancelled()
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            LineLevel::Info => Level::Info,
            LineLevel::Warning => Level::Warning,
        };
        let text = match &line.error {
            Some(error) => format!("{} {error}", line.message),
            None => line.message.clone(),
        };
        self.shell.log(level, log_prefix(line.scope), &text);
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// One update check over `env`: the settings barrier, then the check on a plain thread holding a registrant until it
/// returns. Answers the games with an update.
pub(crate) async fn check_updates_with(env: UpdateEnv) -> Result<Vec<String>, String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("update-check", move || {
        let _held = registrant;
        check_updates(&ProdPorts {
            shell: env.shell.as_ref(),
            shutdown: &env.shutdown,
            attempts: &env.attempts,
        })
    })
    .await
}

/// The native context the boot built.
static NATIVE: OnceLock<Arc<NativeCtx>> = OnceLock::new();

/// Keeps the native context for [`check_updates_in_process`]. Called once from `run_setup`; a second call is ignored.
pub(crate) fn install(native: Arc<NativeCtx>) {
    let _ = NATIVE.set(native);
}

/// [`check_updates_with`] over the running app: the games with an update, in library order, after queueing the
/// unattended updates when `autoUpdateGames` is on.
pub(crate) async fn check_updates_in_process() -> Result<Vec<String>, String> {
    let native = NATIVE.get().cloned().ok_or("checkGameUpdates:not-ready")?;
    let env = UpdateEnv {
        shell: Arc::new(ProdShell {
            native: Arc::clone(&native),
        }),
        native: Some(native),
        shutdown: gamelib_core::shutdown::global().clone(),
        attempts: session_attempts(),
    };
    check_updates_with(env).await
}

/// The `checkGameUpdates` channel over `check`: it takes no argument, and a call carrying one is refused before any check.
pub(crate) async fn check_updates_channel<F, Fut>(args: &[Value], check: F) -> Result<Value, String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Vec<String>, String>>,
{
    if !args.is_empty() {
        return Err(invalid_args("checkGameUpdates", &["(args)"], &["too_big"]));
    }
    check().await.map(|updates| json!(updates))
}

/// `checkGameUpdates` (invoke, slice `app-shell`): the app names with an update.
pub(crate) fn check_game_updates(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { check_updates_channel(&args, check_updates_in_process).await })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    /// The fewest goldens the replay may run over.
    const CASE_FLOOR: usize = 23;

    fn family_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/check_updates")
    }

    fn read_json(path: &PathBuf) -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn goldens() -> BTreeMap<String, Value> {
        fs::read_dir(family_dir())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "MANIFEST.json" && name != "deltas.json")
            .map(|name| {
                let golden = read_json(&family_dir().join(&name));
                (name.strip_suffix(".json").unwrap().to_string(), golden)
            })
            .collect()
    }

    fn word(prefix: Prefix) -> &'static str {
        match prefix {
            Prefix::General => "General",
            Prefix::Backend => "Backend",
            Prefix::Legendary => "Legendary",
            Prefix::Gog => "Gog",
            Prefix::Nile => "Nile",
            Prefix::Steam => "Steam",
            Prefix::Sideload => "Sideload",
            _ => "other",
        }
    }

    /// A fake shell: every read answers from one golden's `input`, the queue is a list.
    #[derive(Default)]
    struct Fake {
        input: Value,
        /// Every log line and every queued element, in the golden's shape.
        effects: Mutex<Vec<Value>>,
        /// Answer `null` for this app's settings.
        unreadable: Option<&'static str>,
        /// The registrants held while the detection pass runs.
        watch: Option<Shutdown>,
        held: Mutex<Vec<&'static str>>,
        /// How many reads were made.
        reads: Mutex<usize>,
    }

    impl Fake {
        fn answered(&self, recorded: &Value) -> Result<Value, String> {
            *self.reads.lock().unwrap() += 1;
            match recorded.get("error").and_then(Value::as_str) {
                Some(error) => Err(error.to_string()),
                None => Ok(recorded.clone()),
            }
        }

        fn game(&self, runner: &str, app_id: &str) -> &Value {
            &self.input["games"][format!("{runner}/{app_id}")]
        }

        fn effects(&self) -> Vec<Value> {
            self.effects.lock().unwrap().clone()
        }

        fn queued_apps(&self) -> Vec<String> {
            self.effects()
                .iter()
                .filter_map(|effect| effect.pointer("/enqueue/params/appName"))
                .map(|app| app.as_str().unwrap().to_string())
                .collect()
        }
    }

    impl UpdateShell for Fake {
        fn auto_update_games(&self) -> Result<bool, String> {
            Ok(self.input["autoUpdateGames"] == true)
        }

        fn run_list_op(&self, op: &'static str) -> Result<Value, String> {
            let runner = match op {
                "gog_list_updateable" => "gog",
                "legendary_list_updateable" => "legendary",
                "nile_list_updates" => "nile",
                other => panic!("unknown list op {other}"),
            };
            self.answered(&self.input["lists"][runner])
        }

        fn detect_steam_updates(&self) -> Result<Value, String> {
            if let Some(shutdown) = &self.watch {
                *self.held.lock().unwrap() = shutdown.drain(Duration::from_millis(1));
            }
            self.answered(&self.input["steam"])
        }

        fn game_settings(&self, runner: &'static str, app_id: &str) -> Result<Value, String> {
            if self.unreadable == Some(app_id) {
                return Ok(Value::Null);
            }
            let ignored = &self.game(runner, app_id)["ignoreGameUpdates"];
            Ok(json!({ "ignoreGameUpdates": ignored }))
        }

        fn game_info(&self, runner: &'static str, app_id: &str) -> Result<Value, String> {
            Ok(self.game(runner, app_id)["info"].clone())
        }

        fn game_available(&self, runner: &'static str, app_id: &str) -> Result<bool, String> {
            Ok(self.game(runner, app_id)["available"] == true)
        }

        fn queue_information(&self) -> Result<Value, String> {
            if let Some(error) = self.input["queueError"].as_str() {
                return Err(format!("Error: {error}"));
            }
            let elements: Vec<Value> = self.input["queued"]
                .as_array()
                .unwrap()
                .iter()
                .map(|params| json!({ "params": params }))
                .collect();
            Ok(json!({ "elements": elements, "finished": [], "state": "idle" }))
        }

        fn enqueue(&self, element: Value) -> Result<(), String> {
            assert!(
                downloads_native::valid_queue_element(&element),
                "the download manager would refuse {element}"
            );
            let app = element["params"]["appName"].as_str().unwrap().to_string();
            self.effects
                .lock()
                .unwrap()
                .push(json!({ "enqueue": element }));
            match self.input["enqueueErrors"][app].as_str() {
                Some(error) => Err(format!("Error: {error}")),
                None => Ok(()),
            }
        }

        fn now_ms(&self) -> u64 {
            self.input["nowMs"].as_u64().unwrap()
        }

        fn log(&self, level: Level, prefix: Prefix, line: &str) {
            let level = match level {
                Level::Info => "info",
                Level::Warning => "warning",
                _ => "other",
            };
            self.effects.lock().unwrap().push(json!({
                "log": level,
                "prefix": word(prefix),
                "message": line,
            }));
        }
    }

    /// The recorded effects as the shell writes them: a line's failure is part of its text.
    fn expected(effects: &Value) -> Vec<Value> {
        effects
            .as_array()
            .unwrap()
            .iter()
            .map(|effect| {
                let mut effect = effect.clone();
                if let Some(error) = effect.as_object_mut().unwrap().remove("error") {
                    let message = effect["message"].as_str().unwrap();
                    effect["message"] =
                        json!(format!("{message} {}", error.as_str().unwrap_or_default()));
                }
                effect
            })
            .collect()
    }

    /// One check over `shell` with the given attempt map.
    fn check(
        shell: &Arc<Fake>,
        shutdown: &Shutdown,
        attempts: &Arc<Attempts>,
    ) -> Result<Vec<String>, String> {
        tauri::async_runtime::block_on(check_updates_with(UpdateEnv {
            shell: Arc::clone(shell) as Arc<dyn UpdateShell>,
            native: None,
            shutdown: shutdown.clone(),
            attempts: Arc::clone(attempts),
        }))
    }

    /// One check in a session whose attempt map holds what the case's `input` names.
    fn run(shell: &Arc<Fake>, shutdown: &Shutdown) -> Result<Vec<String>, String> {
        let attempts = Arc::new(Attempts::default());
        for (app, build) in shell.input["attempted"].as_object().unwrap() {
            attempts.note(app, build.as_str());
        }
        check(shell, shutdown, &attempts)
    }

    /// The named departures from the TypeScript: for each case they name, the effects expected instead.
    fn deltas() -> BTreeMap<String, Value> {
        read_json(&family_dir().join("deltas.json"))
            .as_object()
            .unwrap()
            .values()
            .flat_map(|delta| delta["cases"].as_object().unwrap().clone())
            .collect()
    }

    /// The apps one check queued, in a session whose attempt map is `attempts`, when Steam reports the one stale bridge
    /// app `10` with `target` as its target build.
    fn queued_for_target(attempts: &Arc<Attempts>, target: Option<&str>) -> Vec<String> {
        let mut input = input_of("on--steam-attempted-newer-build");
        input["attempted"] = json!({});
        let state = input["steam"][0].as_object_mut().unwrap();
        match target {
            Some(build) => state.insert("targetBuild".to_string(), json!(build)),
            None => state.remove("targetBuild"),
        };
        let shell = Arc::new(fake(input));
        assert!(check(&shell, &Shutdown::new(), attempts).is_ok());
        shell.queued_apps()
    }

    #[test]
    fn updates_native_skips_a_recorded_build_until_the_target_changes() {
        let attempts = Arc::new(Attempts::default());
        assert_eq!(queued_for_target(&attempts, Some("123")), ["10"]);
        assert!(queued_for_target(&attempts, Some("123")).is_empty());
        assert_eq!(queued_for_target(&attempts, Some("124")), ["10"]);
    }

    #[test]
    fn updates_native_an_unknown_target_records_any_build() {
        let attempts = Arc::new(Attempts::default());
        assert_eq!(queued_for_target(&attempts, None), ["10"]);
        assert!(queued_for_target(&attempts, None).is_empty());
        assert!(queued_for_target(&attempts, Some("124")).is_empty());
        attempts.clear("10");
        assert_eq!(queued_for_target(&attempts, Some("124")), ["10"]);
    }

    fn fake(input: Value) -> Fake {
        Fake {
            input,
            ..Fake::default()
        }
    }

    fn input_of(case: &str) -> Value {
        goldens().remove(case).unwrap()["input"].clone()
    }

    #[test]
    fn updates_native_replays_every_golden_through_the_fake_queue() {
        let goldens = goldens();
        assert!(goldens.len() >= CASE_FLOOR, "{} goldens", goldens.len());
        let deltas = deltas();
        let mut failures = Vec::new();
        for (name, golden) in &goldens {
            let shell = Arc::new(fake(golden["input"].clone()));
            let answer = json!(run(&shell, &Shutdown::new()).unwrap());
            let effects = shell.effects();
            let wanted = expected(match deltas.get(name) {
                Some(delta) => &delta["effects"],
                None => &golden["effects"],
            });
            if effects != wanted {
                failures.push(format!(
                    "{name}: effects {} != {}",
                    json!(effects),
                    json!(wanted)
                ));
            }
            if answer != golden["answer"] {
                failures.push(format!("{name}: answer {answer} != {}", golden["answer"]));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn updates_native_in_process_needs_the_booted_app() {
        assert_eq!(
            tauri::async_runtime::block_on(check_updates_in_process()),
            Err("checkGameUpdates:not-ready".to_string())
        );
    }

    #[test]
    fn updates_native_queues_nothing_for_a_game_whose_settings_cannot_be_read() {
        let shell = Arc::new(Fake {
            unreadable: Some("g1"),
            ..fake(input_of("on--each-runner"))
        });
        assert!(run(&shell, &Shutdown::new()).is_ok());
        assert_eq!(shell.queued_apps(), ["e1", "n1", "10"]);
    }

    #[test]
    fn updates_native_holds_a_registrant_and_starts_nothing_at_exit() {
        let shutdown = Shutdown::new();
        let shell = Arc::new(Fake {
            watch: Some(shutdown.clone()),
            ..fake(input_of("off--each-runner"))
        });
        assert!(run(&shell, &shutdown).is_ok());
        assert_eq!(*shell.held.lock().unwrap(), [REGISTRANT]);
        assert!(shutdown.drain(Duration::from_millis(1)).is_empty());

        // The drains above cancelled the token.
        let shell = Arc::new(fake(input_of("on--each-runner")));
        assert_eq!(run(&shell, &shutdown), Err(SHUTTING_DOWN.to_string()));
        assert_eq!(*shell.reads.lock().unwrap(), 0);
        assert!(shell.effects().is_empty());
    }
}
