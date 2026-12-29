//! The before and after scripts of a Steam game GameLib starts itself (quick 261229-txd).
//!
//! Operator rule, 2026-12-27: the scripts run when GameLib launches the Steam game (Launch without Steam, or a bridged
//! game) and not when the launch is handed to Steam. [`SteamScripts`] is the one [`GameScripts`] both routes share: the
//! direct launch, on macOS, Windows and Linux ([`crate::direct`], [`crate::installed`]) and the bridge session (`gamelib_steambridge::session`). The script run
//! itself is the launch funnel's ([`run_steam_script`]).
//!
//! **One after script per run.** A before script that ran (or none being set) makes an after script owed; the first
//! report that the game is over takes it, so a route may report an end from more than one place.
//!
//! **Shutdown.** The script runner holds a `launch-script` registrant and ends the script with GameLib. A game that
//! GameLib's quit ends, or that outlives GameLib, gets no after script: what is owed is not kept on disk.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_launch::ctx::LaunchCtx as FunnelCtx;
use gamelib_launch::funnel::steam_scripts::{background, run_steam_script, SteamScriptFacts};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::script::ScriptStage;
use gamelib_steambridge::session::ports::GameScripts;
use serde_json::Value;

/// The longest a new launch waits for the previous run's after script, so that "restore" never runs over "prepare". A
/// script that never ends must not block Play.
pub const PREVIOUS_AFTER_WAIT: Duration = Duration::from_secs(60);

/// Looks up the library entry of an appId.
pub type GameInfoReader = Box<dyn Fn(&str) -> Option<Value> + Send + Sync>;

/// What the scripts read, each looked up when a script runs, so the install order at boot does not matter.
pub struct ScriptReaders {
    /// The launch funnel, `None` before the shell installed it.
    pub funnel: Box<dyn Fn() -> Option<Arc<FunnelCtx>> + Send + Sync>,
    /// The environment a script inherits (the user's own).
    pub host: Box<dyn Fn() -> RunnerHost + Send + Sync>,
    /// The library entry of an appId.
    pub game_info: GameInfoReader,
}

#[derive(Default)]
struct App {
    /// The after script this run owes, with the prefix it is told.
    owed: Option<Option<PathBuf>>,
    /// Held while an after script runs.
    after_running: Arc<tokio::sync::Mutex<()>>,
}

/// Runs one script of an appId to its exit; `Err` is a script that could not be started.
type RunScript = Arc<
    dyn Fn(ScriptStage, String, Option<PathBuf>) -> BoxFuture<Result<(), String>> + Send + Sync,
>;

/// [`GameScripts`] over the launch funnel. One per boot.
pub struct SteamScripts {
    run: RunScript,
    apps: Arc<Mutex<HashMap<String, App>>>,
}

fn locked(apps: &Mutex<HashMap<String, App>>) -> MutexGuard<'_, HashMap<String, App>> {
    apps.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs one script; a funnel that is not there runs none, which is no failure.
async fn run(
    readers: &ScriptReaders,
    stage: ScriptStage,
    app_id: &str,
    prefix: Option<PathBuf>,
) -> Result<(), String> {
    let Some(funnel) = (readers.funnel)() else {
        return Ok(());
    };
    let facts = SteamScriptFacts {
        game_info: (readers.game_info)(app_id).unwrap_or(Value::Null),
        prefix: prefix.map(|p| p.to_string_lossy().into_owned()),
    };
    run_steam_script(&funnel, &(readers.host)(), stage, app_id, &facts).await
}

impl SteamScripts {
    pub fn new(readers: ScriptReaders) -> SteamScripts {
        let readers = Arc::new(readers);
        SteamScripts::over(Arc::new(move |stage, app_id, prefix| {
            let readers = Arc::clone(&readers);
            Box::pin(async move { run(&readers, stage, &app_id, prefix).await })
        }))
    }

    fn over(run: RunScript) -> SteamScripts {
        SteamScripts {
            run,
            apps: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl GameScripts for SteamScripts {
    fn before(&self, app_id: &str, prefix: Option<PathBuf>) -> BoxFuture<bool> {
        let (run, apps) = (Arc::clone(&self.run), Arc::clone(&self.apps));
        let app_id = app_id.to_string();
        let previous = {
            let mut apps = locked(&apps);
            let app = apps.entry(app_id.clone()).or_default();
            // An end nobody reported owes nothing any more.
            app.owed = None;
            Arc::clone(&app.after_running)
        };
        Box::pin(async move {
            if tokio::time::timeout(PREVIOUS_AFTER_WAIT, previous.lock())
                .await
                .is_err()
            {
                log::warn!(
                    "Steam {app_id}: the previous run's after script is still running; launching anyway"
                );
            }
            if run(ScriptStage::Before, app_id.clone(), prefix.clone())
                .await
                .is_err()
            {
                return false;
            }
            locked(&apps).entry(app_id).or_default().owed = Some(prefix);
            true
        })
    }

    fn owe(&self, app_id: &str, prefix: Option<PathBuf>) {
        locked(&self.apps)
            .entry(app_id.to_string())
            .or_default()
            .owed = Some(prefix);
    }

    fn after(&self, app_id: &str) {
        let (prefix, running) = {
            let mut apps = locked(&self.apps);
            let Some(app) = apps.get_mut(app_id) else {
                return;
            };
            let Some(prefix) = app.owed.take() else {
                return;
            };
            (prefix, Arc::clone(&app.after_running))
        };
        let Some(tasks) = background() else {
            log::warn!("Steam {app_id}: no runtime for the after script");
            return;
        };
        // Taken here and not in the task, so a Play right after this call already waits for the script.
        let held = running.try_lock_owned();
        let script = (self.run)(ScriptStage::After, app_id.to_string(), prefix);
        tasks.spawn(async move {
            let _held = held;
            // A failure is logged by the run itself.
            let _ = script.await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Ran = Arc<Mutex<Vec<String>>>;

    /// Scripts that record their stage, appId and prefix; an after script takes `after_takes`.
    fn scripts(before_works: bool, after_takes: Duration) -> (SteamScripts, Ran) {
        let ran: Ran = Arc::default();
        let log = Arc::clone(&ran);
        let scripts = SteamScripts::over(Arc::new(move |stage, app_id, prefix| {
            let log = Arc::clone(&log);
            Box::pin(async move {
                let prefix = prefix.map_or("-".to_string(), |p| p.display().to_string());
                if stage == ScriptStage::After {
                    tokio::time::sleep(after_takes).await;
                }
                log.lock()
                    .unwrap()
                    .push(format!("{} {app_id} {prefix}", stage.as_str()));
                if stage == ScriptStage::Before && !before_works {
                    return Err("no".to_string());
                }
                Ok(())
            })
        }));
        (scripts, ran)
    }

    async fn settled(ran: &Ran, count: usize) -> Vec<String> {
        for _ in 0..200 {
            if ran.lock().unwrap().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Long enough for one script too many to show.
        tokio::time::sleep(Duration::from_millis(50)).await;
        ran.lock().unwrap().clone()
    }

    #[tokio::test]
    async fn a_run_owes_one_after_script_however_often_its_end_is_reported() {
        let (scripts, ran) = scripts(true, Duration::ZERO);
        scripts.after("1");
        assert!(scripts.before("1", Some(PathBuf::from("b"))).await);
        scripts.after("2");
        scripts.after("1");
        scripts.after("1");
        assert_eq!(settled(&ran, 2).await, ["before 1 b", "after 1 b"]);
    }

    #[tokio::test]
    async fn a_before_script_that_could_not_start_owes_nothing() {
        let (scripts, ran) = scripts(false, Duration::ZERO);
        assert!(!scripts.before("1", None).await);
        scripts.after("1");
        assert_eq!(settled(&ran, 1).await, ["before 1 -"]);
    }

    #[tokio::test]
    async fn a_game_picked_up_at_boot_owes_its_after_script() {
        let (scripts, ran) = scripts(true, Duration::ZERO);
        scripts.owe("1", None);
        scripts.after("1");
        assert_eq!(settled(&ran, 1).await, ["after 1 -"]);
    }

    #[tokio::test]
    async fn the_next_before_script_waits_for_the_previous_after_script() {
        let (scripts, ran) = scripts(true, Duration::from_millis(100));
        assert!(scripts.before("1", None).await);
        scripts.after("1");
        assert!(scripts.before("1", None).await);
        assert_eq!(
            settled(&ran, 3).await,
            ["before 1 -", "after 1 -", "before 1 -"]
        );
    }
}
