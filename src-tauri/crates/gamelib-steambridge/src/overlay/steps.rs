//! The overlay preparation's two ports (Phase 97.2-04).
//!
//! [`OverlaySteps`] is every effect the TypeScript `prepareTcpOverlay` reaches that is neither a file of the overlay's own
//! tree nor the clone core: the title's stored overlay choice and its known fixes (the policy's two inputs), the CrossOver
//! locator, the bridge bottle settings read again after a registration or a runner clear, and the wineserver end. The
//! clone goes through 97.1's [`crate::clone`] core over its own tool port, and the overlay's files are read directly
//! (`overlay::inputs`, `overlay::input_fix`), so neither is a step.
//!
//! [`OverlayStatePort`] is the two engine pushes the in-app notices need: the setup-failure notice
//! (`publish_overlay_notice`) and the abnormal-exit notice (`publish_overlay_exit_notice`, 97.2-07). Both re-push the last
//! engine state with a fresh sequence number, runner `steam`.
//!
//! Both are ports so the preparation is a function over scripted answers (`golden_overlay_prepare`), and so the production
//! fills (97.2-05) are the only code that reaches the engine, the settings and the wineserver stop.
//!
//! **Fixed words.** An `Err` of a read is a fixed word: nothing a port answers carries a path or a thrown error's text
//! (T-28-04).
//!
//! **The production fills (97.2-05).** [`ProdOverlaySteps`] answers [`OverlaySteps`] over the engine context (the stored
//! choice, the CrossOver locator), the known-fix context, the head's settings source and runner registry (the bridge settings
//! a registration or a clear changes) and the bottle context (the wineserver end, `bottle::stop::end_session_with`).
//! [`ProdOverlayStatePort`] answers [`OverlayStatePort`] over the engine's two publishes. Built dark (D-13): nothing in
//! `src-tauri/src` constructs either before the 97.3 cutover.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::ExitBudget;
use gamelib_engine::ctx::EngineCtx;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::types::Runner;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::Value;

use super::notice::OverlayStep;
use crate::bottle::stop::end_session_with_off_runtime;
use crate::bottle::{BottleCtx, BottleFacts};
use crate::clone::detect::resolve_crossover_root;
use crate::drm::setup::DRM_END_SESSION_TIMEOUT_MS;
use crate::head::ports::SettingsSource;
use crate::head::settings::{bridge_bottle_settings, RunnerRegistry};

/// The name the overlay's end-of-session `wineserver -k` holds on the shutdown while it runs.
pub const END_SESSION_REGISTRANT: &str = "steambridge-overlay-end-session";

/// The longest a wineserver end waits: what `ExitBudget::DEFAULT` leaves the drains, in milliseconds.
fn end_session_budget_ms() -> u64 {
    u64::try_from(ExitBudget::DEFAULT.drain_budget().as_millis()).unwrap_or(u64::MAX)
}

/// The wineserver end of a bottle's session, the policy's inputs, the CrossOver locator and the bridge bottle settings.
pub trait OverlaySteps: Send + Sync {
    /// `readStoredOverlayOverride`: the title's stored `steamOverlayOverride` as the file holds it (unvalidated: only the
    /// strings `on` and `off` count). `None` for a title with none; `Err` when the read itself failed, which makes the
    /// policy fail open (`overlay policy failed`).
    fn stored_override(&self, app_id: &str) -> Result<Option<Value>, &'static str>;

    /// Whether a known fix of the title sets `steamGameOverlay` to `off` (`readKnownFixes(..)?.steamGameOverlay === 'off'`).
    /// `Err` when the read itself failed.
    fn known_fix_overlay_off(&self, app_id: &str) -> Result<bool, &'static str>;

    /// Where CrossOver's `bin` directory is (`defaultResolveBinDir`): the engine's locator, `None` when it finds none or
    /// fails.
    fn crossover_bin_dir(&self) -> BoxFuture<Option<String>>;

    /// `getBridgeBottleSettings`: the settings a bridged launch of `app_id` starts from now, a registered runner winning.
    /// `Err` is the TypeScript's throw (a bad app id, or settings with no wine).
    fn bridge_bottle_settings(&self, app_id: &str) -> Result<GameSettingsView, &'static str>;

    /// `endPerGameBridgeBottleSessionWith`: ends the wineserver of `runner_bin_dir` (the stock CrossOver's when `None`)
    /// for `bottle`, within `timeout_ms`. Never fails: a kill that ran or one that did not is the same to the caller.
    fn end_session_with(
        &self,
        app_id: String,
        bottle: Option<String>,
        facts: Option<BottleFacts>,
        runner_bin_dir: Option<PathBuf>,
        timeout_ms: u64,
    ) -> BoxFuture<()>;
}

/// An engine push that could not be made at all (the TypeScript's `publishOverlayNotice` rejecting), as opposed to one
/// that was made and said it published nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushRefused;

/// The two engine pushes (`publish_overlay_notice`, `publish_overlay_exit_notice`), both for runner `steam`.
pub trait OverlayStatePort: Send + Sync {
    /// The in-app notice of an overlay setup failure. `Ok(published)` is whether the engine pushed it.
    fn publish_overlay_notice(
        &self,
        app_id: String,
        step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>>;

    /// The in-app notice of an overlay launch that exited abnormally. `Ok(published)` is whether the engine pushed it.
    fn publish_overlay_exit_notice(&self, app_id: String) -> BoxFuture<Result<bool, PushRefused>>;
}

/// The runner every overlay push is for: Steam's engine state key.
const STEAM_RUNNER: &str = "steam";

/// What [`ProdOverlaySteps`] is built from: the contexts the shell already holds.
pub struct OverlayStepsParts {
    /// The engine's context: the title's stored config and the CrossOver locator.
    pub engine: Arc<EngineCtx>,
    /// The known-fix layers (`readKnownFixes`).
    pub known_fix: Arc<KnownFixCtx>,
    /// The global settings and CrossOver's wine, which the bridge bottle settings are composed from.
    pub settings: Arc<dyn SettingsSource>,
    /// The head's runner registry: a registered runner wins in the bridge bottle settings.
    pub runners: Arc<RunnerRegistry>,
    /// The bottle ops' context (the wineserver end goes through the engine's string ops).
    pub bottle: BottleCtx,
}

/// The production [`OverlaySteps`].
pub struct ProdOverlaySteps {
    parts: OverlayStepsParts,
}

impl ProdOverlaySteps {
    pub fn new(parts: OverlayStepsParts) -> ProdOverlaySteps {
        ProdOverlaySteps { parts }
    }
}

impl OverlaySteps for ProdOverlaySteps {
    fn stored_override(&self, app_id: &str) -> Result<Option<Value>, &'static str> {
        // `readStoredOverlayOverride`: the stored entry's member as the file holds it, unvalidated (the policy keeps only the
        // strings `on` and `off`). A missing or unreadable file is no entry, as `readStoredTitleConfig` answered, never a throw.
        Ok(
            gamelib_engine::config::read_stored_game_config(&self.parts.engine, app_id)
                .and_then(|entry| entry.get("steamOverlayOverride").cloned()),
        )
    }

    fn known_fix_overlay_off(&self, app_id: &str) -> Result<bool, &'static str> {
        Ok(
            gamelib_knownfix::reader::read_known_fixes(
                &self.parts.known_fix,
                app_id,
                Runner::Steam,
            )
            .is_some_and(|fixes| fixes.steam_game_overlay == Some(Value::from("off"))),
        )
    }

    fn crossover_bin_dir(&self) -> BoxFuture<Option<String>> {
        let engine = Arc::clone(&self.parts.engine);
        Box::pin(async move { resolve_crossover_root(&engine).await })
    }

    fn bridge_bottle_settings(&self, app_id: &str) -> Result<GameSettingsView, &'static str> {
        bridge_bottle_settings(&*self.parts.settings, &self.parts.runners, app_id)
    }

    fn end_session_with(
        &self,
        app_id: String,
        bottle: Option<String>,
        facts: Option<BottleFacts>,
        runner_bin_dir: Option<PathBuf>,
        timeout_ms: u64,
    ) -> BoxFuture<()> {
        let ctx = self.parts.bottle.clone();
        // The bound is the preparation's own (the DRM setup's, 15 s) when none is asked, and never more than what the exit
        // budget leaves the drains (3.5 s): the end holds a registrant, so a bound longer than the quit's would be waited
        // out as an overrun (97.2 WR-04).
        let timeout_ms = if timeout_ms == 0 {
            DRM_END_SESSION_TIMEOUT_MS
        } else {
            timeout_ms
        }
        .min(end_session_budget_ms());
        Box::pin(async move {
            // Taken before the token is read, held to the end however the end comes (the Rust shutdown contract).
            let _registrant = ctx.shutdown.register(END_SESSION_REGISTRANT);
            let token = ctx.shutdown.token();
            if token.is_cancelled() {
                // A quit that began first: the quit's own kill (the record's launch-time `QuitKill`) ends the bottle.
                return;
            }
            let Some(facts) = facts else {
                // The TypeScript's `endPerGameBridgeBottleSessionWith` caught the facts read and went on without a stop.
                log::warn!(
                    "SteamGame: appId {app_id} the bottle facts could not be read, no wineserver is ended"
                );
                return;
            };
            // `wineserver -k` and the reap block, and the engine refuses them on any thread with a runtime entered, so they run
            // on a plain thread. A quit abandons the wait (the thread ends by its own bound), so the registrant is released
            // inside the exit budget. The thread is handed no registrant for that reason (97.2 WR-04): this one is the only one.
            let work = end_session_with_off_runtime(
                ctx,
                app_id,
                bottle,
                facts,
                runner_bin_dir
                    .as_deref()
                    .and_then(Path::to_str)
                    .map(str::to_string),
                timeout_ms,
                None,
            );
            tokio::select! {
                biased;
                () = token.cancelled() => {}
                _ = work => {}
            }
        })
    }
}

/// The production [`OverlayStatePort`]: the engine's two publishes, runner `steam`, the app id as the app name.
pub struct ProdOverlayStatePort {
    engine: Arc<EngineCtx>,
}

impl ProdOverlayStatePort {
    pub fn new(engine: Arc<EngineCtx>) -> ProdOverlayStatePort {
        ProdOverlayStatePort { engine }
    }
}

impl OverlayStatePort for ProdOverlayStatePort {
    fn publish_overlay_notice(
        &self,
        app_id: String,
        step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        let published = gamelib_engine::state::publish::publish_overlay_notice(
            &self.engine,
            STEAM_RUNNER,
            &app_id,
            step.as_str(),
        );
        Box::pin(async move { Ok(published) })
    }

    fn publish_overlay_exit_notice(&self, app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        let published = gamelib_engine::state::publish::publish_overlay_exit_notice(
            &self.engine,
            STEAM_RUNNER,
            &app_id,
        );
        Box::pin(async move { Ok(published) })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EnginePaths, Platform};
    use gamelib_store::host::StoreHost;
    use serde_json::json;

    use super::*;
    use crate::head::prod::ProdSettingsSource;
    use crate::overlay::policy::{parse_overlay_override, OverlayOverride};
    use crate::ports::BridgeEngine;

    /// A bottle engine that records every op: a stop that should not run shows up here.
    struct RecordingEngine(Mutex<Vec<String>>);

    impl BridgeEngine for RecordingEngine {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(op.to_string());
            Err("recorded".to_string())
        }
    }

    fn engine_in(root: &std::path::Path) -> Arc<EngineCtx> {
        Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: root.join("tools"),
                user_data: root.join("app"),
                app_folder: root.join("app"),
                user_home: root.join("home"),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        ))
    }

    fn steps_over(
        engine: &Arc<EngineCtx>,
        bottle_engine: Arc<RecordingEngine>,
    ) -> ProdOverlaySteps {
        let settings_engine = Arc::clone(engine);
        ProdOverlaySteps::new(OverlayStepsParts {
            engine: Arc::clone(engine),
            known_fix: Arc::new(KnownFixCtx::new(
                Arc::clone(engine),
                None,
                "https://relay.test",
                "0.0.0",
            )),
            settings: Arc::new(ProdSettingsSource::new(
                move || Some(Arc::clone(&settings_engine)),
                gamelib_engine::config::SettingsFacts::default,
            )),
            runners: Arc::new(RunnerRegistry::new()),
            bottle: BottleCtx::new(
                bottle_engine,
                engine.paths.user_home.clone(),
                Shutdown::new(),
            ),
        })
    }

    fn no_bottle_ops() -> Arc<RecordingEngine> {
        Arc::new(RecordingEngine(Mutex::new(Vec::new())))
    }

    /// Open Question 5 (97.2-05, verified, not assumed): the per-game config `seedOverlayOverride` of the oracle's `headRig.ts`
    /// writes (`{ "<appId>": { "steamOverlayOverride": <value> } }`, two-space JSON, a trailing newline) reads back through
    /// `gamelib_engine::config::read_stored_game_config` and the policy's parse as `on`, `off` or `automatic`: a member that
    /// is not `on` or `off`, a number, an absent member, a config that is not JSON and a missing file all read as
    /// automatic. (The engine override read beside it, `ProdEnginePorts::stored_override`, reads `engineOverride` and
    /// `steamEngineOverride` only: `head::prod`'s own test holds that a `steamOverlayOverride` entry answers none.)
    #[test]
    fn the_stored_overlay_choice_reads_back_as_the_typescript_wrote_it() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let games = dir.path().join("app/GamesConfig");
        std::fs::create_dir_all(&games).expect("make GamesConfig");
        let seed = |app: &str, body: &str| {
            std::fs::write(games.join(format!("{app}.json")), body).expect("seed a config")
        };
        let shaped = |app: &str, member: &str| {
            format!("{{\n  \"{app}\": {{\n    \"steamOverlayOverride\": {member}\n  }}\n}}\n")
        };
        seed("1", &shaped("1", "\"on\""));
        seed("2", &shaped("2", "\"off\""));
        seed("3", &shaped("3", "\"automatic\""));
        seed(
            "4",
            "{\n  \"4\": {\n    \"enviromentOptions\": []\n  }\n}\n",
        );
        seed("5", &shaped("5", "7"));
        seed("6", "this is not json");
        let engine = engine_in(dir.path());
        let steps = steps_over(&engine, no_bottle_ops());
        let read = |app: &str| {
            let stored = steps
                .stored_override(app)
                .expect("a read never fails")
                .clone();
            parse_overlay_override(stored.as_ref())
        };
        assert_eq!(read("1"), OverlayOverride::On);
        assert_eq!(read("2"), OverlayOverride::Off);
        assert_eq!(read("3"), OverlayOverride::Automatic, "automatic");
        assert_eq!(read("4"), OverlayOverride::Automatic, "absent");
        assert_eq!(read("5"), OverlayOverride::Automatic, "a number");
        assert_eq!(read("6"), OverlayOverride::Automatic, "not JSON");
        assert_eq!(read("7"), OverlayOverride::Automatic, "no file");
        // The member as the store holds it: a string passes through unvalidated (the policy keeps only `on` and `off`), and
        // the engine's game-settings document drops a member that is not text, so a number reads as no member at all. Either
        // way the policy's answer is the TypeScript's `parseOverlayOverride(7)`: automatic.
        assert_eq!(
            steps.stored_override("1").expect("read"),
            Some(json!("on")),
            "the stored read passes the text through"
        );
        assert_eq!(
            steps.stored_override("3").expect("read"),
            Some(json!("automatic")),
            "an unvalidated word passes through and parses as automatic"
        );
        assert_eq!(
            steps.stored_override("5").expect("read"),
            None,
            "a number is not a stored choice"
        );
    }

    #[test]
    fn a_known_fix_turns_the_overlay_off_only_when_it_says_off() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let engine = engine_in(dir.path());
        let fixes = dir.path().join("app/fixes/local");
        std::fs::create_dir_all(&fixes).expect("make the local fixes");
        let seed = |app: &str, body: &str| {
            std::fs::write(fixes.join(format!("{app}-steam.json")), body).expect("seed a fix")
        };
        seed("1", r#"{"steamGameOverlay":"off"}"#);
        // `on` is not a value the fix allow-list admits, so it is dropped: the title has no fix that turns anything off.
        seed("2", r#"{"steamGameOverlay":"on","launchArgs":["-x"]}"#);
        seed("3", r#"{"launchArgs":["-x"]}"#);
        let steps = steps_over(&engine, no_bottle_ops());
        assert_eq!(steps.known_fix_overlay_off("1"), Ok(true));
        assert_eq!(steps.known_fix_overlay_off("2"), Ok(false));
        assert_eq!(steps.known_fix_overlay_off("3"), Ok(false));
        assert_eq!(steps.known_fix_overlay_off("4"), Ok(false), "no fix at all");
    }

    #[tokio::test]
    async fn the_state_port_publishes_for_runner_steam_and_answers_what_the_engine_answers() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let engine = engine_in(dir.path());
        let port = ProdOverlayStatePort::new(Arc::clone(&engine));
        // Nothing was published for the title: the engine publishes nothing, and says so.
        assert_eq!(
            port.publish_overlay_notice("206060".to_string(), OverlayStep::Shim)
                .await,
            Ok(false)
        );
        assert_eq!(
            port.publish_overlay_exit_notice("206060".to_string()).await,
            Ok(false)
        );
        // A launch decision records the title's engine state, under runner `steam` and the app id as the name.
        let recorded = gamelib_engine::dispatch(
            "engine_state_record_decision",
            &[json!({
                "runner": "steam",
                "appName": "206060",
                "bottleName": "GameLibSteamBridge-206060",
                "override": "automatic",
                "selection": {
                    "kind": "crossover",
                    "reason": "cx-healthy",
                    "crossoverBuild": "24.0.2",
                    "binDir": "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin"
                },
                "preflight": {
                    "kind": "healthy",
                    "binDir": "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin",
                    "build": "24.0.2",
                    "trialDaysRemaining": null
                },
                "facts": {
                    "bottle": "GameLibSteamBridge-206060",
                    "overlayEligible": true,
                    "overrideEligible": true,
                    "perGameBottleName": "GameLibSteamBridge-206060",
                    "prefixKind": "bottle",
                    "wineToolsEligible": true
                }
            })],
            &engine,
        )
        .await;
        assert!(recorded.is_ok(), "{recorded:?}");
        assert_eq!(
            port.publish_overlay_notice("206060".to_string(), OverlayStep::Shim)
                .await,
            Ok(true)
        );
        assert_eq!(
            port.publish_overlay_exit_notice("206060".to_string()).await,
            Ok(true)
        );
        // Another title's state is untouched: the app id is the key.
        assert_eq!(
            port.publish_overlay_notice("206061".to_string(), OverlayStep::Env)
                .await,
            Ok(false)
        );
    }

    #[tokio::test]
    async fn a_wineserver_end_with_no_facts_ends_nothing() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let engine = engine_in(dir.path());
        let ops = no_bottle_ops();
        let steps = steps_over(&engine, Arc::clone(&ops));
        steps
            .end_session_with(
                "206060".to_string(),
                Some("GameLibSteamBridge-206060".to_string()),
                None,
                None,
                DRM_END_SESSION_TIMEOUT_MS,
            )
            .await;
        assert!(
            ops.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty(),
            "no engine op ran"
        );
    }

    #[tokio::test]
    async fn a_wineserver_end_with_facts_goes_through_the_bottle_ports() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let engine = engine_in(dir.path());
        // The pre-checks want the app's own bottle on disk before they ask the engine for anything.
        std::fs::create_dir_all(gamelib_steaminstall::bridge_facts::bottle_dir(
            &engine.paths.user_home,
            "GameLibSteamBridge-206060",
        ))
        .expect("make the bottle");
        let ops = no_bottle_ops();
        let steps = steps_over(&engine, Arc::clone(&ops));
        steps
            .end_session_with(
                "206060".to_string(),
                Some("GameLibSteamBridge-206060".to_string()),
                Some(BottleFacts::default()),
                None,
                DRM_END_SESSION_TIMEOUT_MS,
            )
            .await;
        // The bottle's wineserver end asks the engine's string ops (here, refused): the call reached them, on the one 15 s bound.
        assert!(
            !ops.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty(),
            "the end reached the bottle's engine ops"
        );
    }

    /// 97.3 gate G1: the head awaits this end on a tokio runtime, and the shell's engine refuses every thread with a runtime
    /// entered. The end once ran in `spawn_blocking`, so no `wineserver -k` and no reap ever ran, and the game (WINEMSYNC=1)
    /// met the demo-status probe's non-msync wineserver and exited 1.
    #[test]
    fn a_wineserver_end_awaited_on_the_heads_runtime_kills_and_reaps() {
        use crate::bottle::stop::shell_rule::{names, ShellRuleEngine};

        let dir = tempfile::tempdir().expect("a temp dir");
        let engine = engine_in(dir.path());
        std::fs::create_dir_all(gamelib_steaminstall::bridge_facts::bottle_dir(
            &engine.paths.user_home,
            "GameLibSteamBridge-206060",
        ))
        .expect("make the bottle");
        let ops = Arc::new(ShellRuleEngine::default());
        let settings_engine = Arc::clone(&engine);
        let steps = ProdOverlaySteps::new(OverlayStepsParts {
            engine: Arc::clone(&engine),
            known_fix: Arc::new(KnownFixCtx::new(
                Arc::clone(&engine),
                None,
                "https://relay.test",
                "0.0.0",
            )),
            settings: Arc::new(ProdSettingsSource::new(
                move || Some(Arc::clone(&settings_engine)),
                gamelib_engine::config::SettingsFacts::default,
            )),
            runners: Arc::new(RunnerRegistry::new()),
            bottle: BottleCtx::new(ops.clone(), engine.paths.user_home.clone(), Shutdown::new()),
        });
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");
        let end = |runner_bin_dir: Option<&str>| {
            let work = steps.end_session_with(
                "206060".to_string(),
                Some("GameLibSteamBridge-206060".to_string()),
                Some(BottleFacts::default()),
                runner_bin_dir.map(PathBuf::from),
                DRM_END_SESSION_TIMEOUT_MS,
            );
            // Spawned, as the head's run is: awaited from a worker of the runtime.
            runtime
                .block_on(async { tokio::spawn(work).await })
                .expect("the end did not panic");
            ops.take()
        };

        // The stock server the engine pre-flight's probe booted: CrossOver's own wineserver, resolved first.
        let ran = end(None);
        assert_eq!(
            names(&ran),
            [
                "engine_cx_resolve_bin_dir",
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(ran[1].1["wineserverBin"], json!("/cx/bin/wineserver"));
        assert_eq!(ran[1].1["bottleName"], json!("GameLibSteamBridge-206060"));

        // A runner change: the previous runner's wineserver, with no resolve.
        let ran = end(Some("/prev/bin"));
        assert_eq!(
            names(&ran),
            [
                "engine_bottle_kill_wineserver",
                "engine_bottle_reap_survivors"
            ]
        );
        assert_eq!(ran[0].1["wineserverBin"], json!("/prev/bin/wineserver"));
    }
}
