//! The first half of `prepareWineLaunch` (`launcher.ts`): everything up to the store-setup point.
//!
//! In the TypeScript order it overlays the engine's launch settings, checks the game's wine is valid and stops
//! when it is not (quick 261205-0ya), on macOS with a CrossOver wine checks the bottle exists, reads the
//! winetricks log for the launch log, leaves a slot for the EOS overlay line (Linux, Legendary), warns when
//! offline mode is set for a game that cannot run offline, creates the wine prefix when it is missing
//! (`verify_wine_prefix`, in process), names the prefix or CrossOver bottle folder and records the game in its
//! `installed_games` file.
//!
//! D-30 and D-26 interim: the store-setup hook (`launchHooks[runner].prepareLaunch`, the GOG, Legendary and Nile
//! setup) stays TypeScript and runs between this step and 88.1-13's finish step in the launcher adapter
//! (88.1-15); `prefixUpdated` is what tells the adapter to run it, and 88.3 moves that seam behind the
//! manager hooks. The per-game log is written by the TS `LogWriter`, so this step returns its lines as data, in
//! the order the TS wrote them: `{ level, parts }`, or `{ slot: "eosOverlay" }` where the adapter writes
//! `EOS Overlay: Enabled` or `Not enabled` from the runner's `isOverlayEnabled` hook. The app's own app-log
//! line names a path and stays the adapter's, written when `prefixUpdated` is true from the reply's
//! `updatedFolder`: `Created/Updated Wineprefix at <prefix>` for a wine prefix, `Updated CrossOver bottle
//! "<name>" at <folder>` for a CrossOver bottle (quick 261206-dgv; the TS named the stored prefix, which
//! CrossOver never uses).
//!
//! The reply's `settings` are the launch settings the finish step is handed.

use std::path::Path;

use gamelib_engine::ctx::Platform;
use gamelib_engine::key::engine_key_for;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use gamelib_wine::wine_cmd::prefix::verify_wine_prefix;
use gamelib_wine::wine_cmd::{WineHost, WineKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::deps::PrepareDeps;
use super::installed_games;
use super::launch::{LogEntry, RunnerArg};
use super::settings_log::js_truthy;
use crate::ctx::LaunchCtx;

/// What the begin step is told about the game. Strict: an unknown key is a bad argument.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareWineBeginArgs {
    pub runner: RunnerArg,
    pub app_name: String,
    pub title: String,
    /// `Boolean(gameInfo.canRunOffline)`.
    #[serde(default)]
    pub can_run_offline: bool,
    /// `gameInfo.folder_name`.
    #[serde(default)]
    pub folder_name: Option<String>,
    /// The merged `GameSettings` of the game (a JSON object), before the engine's overlay.
    pub stored_settings: Value,
}

/// One line of the begin step's launch log, in the order the TS wrote it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum BeginEntry {
    /// `logWriter.logInfo(...parts)` or `logWarning(...parts)`.
    Line(LogEntry),
    /// Where the adapter writes the EOS overlay line, from the runner's `isOverlayEnabled` hook.
    Slot { slot: &'static str },
}

/// The folder whose `installed_games` gained this game: the wine prefix or, on macOS with a CrossOver wine, the
/// bottle folder `whoami --verbose` reported, named by `crossover_bottle`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedFolder {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crossover_bottle: Option<String>,
}

/// The begin step's answer: the TS `LaunchPreperationResult` fields it decides (`success`, `failureReason`),
/// whether the prefix or bottle gained this game (`prefixUpdated`, what runs the store-setup hook), the launch
/// settings the finish step is handed and the launch log lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareWineBeginReply {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
    pub prefix_updated: bool,
    /// Present exactly when `prefix_updated` is true: the folder that gained the game.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_folder: Option<UpdatedFolder>,
    /// Only on success: the settings the rest of the step runs with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Value>,
    pub log: Vec<BeginEntry>,
}

impl PrepareWineBeginReply {
    fn failed(reason: Option<String>, log: Vec<BeginEntry>) -> PrepareWineBeginReply {
        PrepareWineBeginReply {
            success: false,
            failure_reason: reason,
            prefix_updated: false,
            updated_folder: None,
            settings: None,
            log,
        }
    }
}

fn line(level: &'static str, text: String) -> BeginEntry {
    BeginEntry::Line(LogEntry {
        level,
        parts: vec![Value::String(text)],
    })
}

/// The warning the TS logged for offline mode on a game that cannot run offline.
const OFFLINE_WARNING: &str = "Warning: 'offlineMode' is turned on but the game does not support offline mode. Disable 'offlineMode' in the game's settings.";

/// The in-app error dialog of a missing CrossOver bottle (`showDialogBoxModalAuto`, type `ERROR`): the window is
/// raised and one dialog sent, with no system notification and no acknowledgement id (the dialog carries no
/// confirmation the launch waits for).
fn show_bottle_missing(ctx: &LaunchCtx, bottle: &str) {
    let Some(ui) = ctx.engine.ui.as_deref() else {
        return;
    };
    let none = Map::<String, Value>::new();
    let mut params = Map::new();
    params.insert("bottle_name".to_string(), json!(bottle));
    let title = ctx.engine.i18n.t(
        "box.error.cx-bottle-not-found.title",
        "CrossOver bottle not found",
        &none,
    );
    let message = ctx.engine.i18n.t(
        "box.error.cx-bottle-not-found.message",
        "The CrossOver bottle \"{{bottle_name}}\" does not exist, can't launch!",
        &params,
    );
    ui.raise_main_window();
    ui.show_dialog(&title, &message, "ERROR", "");
}

/// Whether the CrossOver bottle `bottle` exists: its `cxbottle.conf` under the user's CrossOver bottles
/// folder. The name is joined to the path as the TS joined it (T-88.1-29); only existence is probed.
fn crossover_bottle_exists(ctx: &LaunchCtx, bottle: &str) -> bool {
    let bottles = ctx
        .engine
        .paths
        .user_home
        .join("Library/Application Support/CrossOver/Bottles");
    // A string join, as `path.join` does: a bottle name that is an absolute path stays under the folder.
    let conf = format!("{}/{bottle}/cxbottle.conf", bottles.to_string_lossy());
    Path::new(&conf).exists()
}

/// `prepareWineLaunch` up to the store-setup point. `Err` is a fixed reason (`bad-args` for settings that are
/// not game settings, `failed` for a wine prefix or an `installed_games` file that could not be written); the
/// causes name paths, which are logged as fixed text and never returned.
pub async fn prepare_wine_begin(
    ctx: &LaunchCtx,
    deps: &dyn PrepareDeps,
    args: PrepareWineBeginArgs,
    host: &WineHost,
) -> Result<PrepareWineBeginReply, &'static str> {
    const BAD_ARGS: &str = "bad-args";
    const FAILED: &str = "failed";

    if !args.stored_settings.is_object() {
        return Err(BAD_ARGS);
    }
    let platform = ctx.engine.platform;
    let runner = args.runner.0;
    let key = engine_key_for(runner.as_str(), &args.app_name);
    let settings = deps.launch_settings(key, args.stored_settings);
    let view: GameSettingsView = serde_json::from_value(settings.clone()).map_err(|_| BAD_ARGS)?;
    let wine_is_crossover = view.wine_version.kind == WineKind::Crossover;

    if !deps.valid_wine(&view.wine_version) {
        // An invalid game wine stops the step whatever the default wine is (quick 261205-0ya,
        // `golden/prepare_wine/deltas.json` `game-wine-invalid-stops-early`), with the both-invalid answer. The
        // launch funnel's `check_wine` runs first and offers the default wine interactively, so this is a guard
        // and the default is never used here. Its validity is still asked because the TS asked it and the
        // recordings hold the request; the TS carried on with the game's own wine when the default was valid.
        let _default_is_valid = deps
            .global_default_wine()
            .is_some_and(|default| deps.valid_wine(&default));
        return Ok(PrepareWineBeginReply::failed(None, Vec::new()));
    }

    // Verify that the CrossOver bottle exists.
    if platform == Platform::Mac
        && wine_is_crossover
        && !crossover_bottle_exists(ctx, &view.wine_crossover_bottle)
    {
        show_bottle_missing(ctx, &view.wine_crossover_bottle);
        return Ok(PrepareWineBeginReply::failed(
            Some(format!(
                "CrossOver bottle \"{}\" does not exist",
                view.wine_crossover_bottle
            )),
            Vec::new(),
        ));
    }

    let mut log: Vec<BeginEntry> = Vec::new();

    let installed = deps.winetricks_installed(&settings, runner, &args.app_name);
    log.push(line(
        "info",
        format!("Winetricks packages: {}\n\n", installed.join(", ")),
    ));

    // Only Legendary on Linux has the overlay hook: on Windows the overlay is installed globally, on macOS it
    // does not work.
    if platform == Platform::Linux && runner == gamelib_knownfix::types::Runner::Legendary {
        log.push(BeginEntry::Slot { slot: "eosOverlay" });
    }

    let offline_mode = settings.get("offlineMode").is_some_and(js_truthy);
    if offline_mode && !args.can_run_offline {
        log.push(line("warning", OFFLINE_WARNING.to_string()));
    }

    // Creates the wine prefix when it is missing (`wineboot --init`, or umu's `createprefix`), in process.
    if verify_wine_prefix(&ctx.wine, &view, host).await.is_err() {
        return Err(FAILED);
    }

    let mut prefix_or_bottle_folder = Some(view.wine_prefix.clone());
    let mut crossover_bottle: Option<String> = None;
    if platform == Platform::Mac && wine_is_crossover {
        prefix_or_bottle_folder = deps.crossover_bottle_folder(view.clone()).await;
        crossover_bottle = Some(view.wine_crossover_bottle.clone());
    }

    // The folder is null when the CrossOver bottle is not configured properly, and empty when no prefix is.
    let mut prefix_updated = false;
    let mut updated_folder = None;
    if let Some(folder) = prefix_or_bottle_folder.filter(|folder| !folder.is_empty()) {
        match installed_games::update(Path::new(&folder), &args.app_name) {
            Ok(updated) => {
                prefix_updated = updated;
                if updated {
                    updated_folder = Some(UpdatedFolder {
                        path: folder,
                        crossover_bottle,
                    });
                }
            }
            Err(_) => {
                if let Some(app_log) = &ctx.engine.log {
                    app_log.error("the installed_games file could not be updated");
                }
                return Err(FAILED);
            }
        }
    }

    Ok(PrepareWineBeginReply {
        success: true,
        failure_reason: None,
        prefix_updated,
        updated_folder,
        settings: Some(settings),
        log,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths};
    use gamelib_engine::testing::ScriptedSpecRunner;
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;
    use gamelib_wine::wine_cmd::WineInstallation;

    use super::super::deps::testing::{Call, ScriptedPrepareDeps};
    use super::*;

    /// A context over a fake home on `platform` whose spawn runner has nothing scripted, so any spawn the step
    /// makes is recorded as unscripted (a copy of `launch.rs`'s, with the runner handed back).
    fn ctx_on(home: &FakeHome, platform: Platform) -> (LaunchCtx, Arc<ScriptedSpecRunner>) {
        let root = home.root().to_path_buf();
        let runner = Arc::new(ScriptedSpecRunner::new(Vec::new()));
        let engine = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                platform,
                EnginePaths {
                    tools_path: root.join("tools"),
                    user_data: root.join("data"),
                    app_folder: root.join("app"),
                    user_home: root.clone(),
                    temp: root.join("tmp"),
                },
                Shutdown::new(),
            )
            .with_proc(runner.clone()),
        );
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "t",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                temp: root.join("tmp"),
                public_dir: None,
            },
            "t".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        (LaunchCtx::new(engine, knownfix, wine, info), runner)
    }

    /// A wine under the fake home. Its binary is not on disk, so the step's in-process prefix check never spawns.
    fn wine_in(root: &str, name: &str, folder: &str, kind: &str) -> WineInstallation {
        serde_json::from_value(json!({
            "bin": format!("{root}/{folder}/bin/wine"),
            "name": name,
            "type": kind,
        }))
        .unwrap()
    }

    /// What one begin step did.
    struct Run {
        reply: PrepareWineBeginReply,
        calls: Vec<Call>,
        spawns: usize,
        prefix_exists: bool,
        /// The fake home's root, with forward slashes.
        root: String,
    }

    /// One begin step for game `app1` (Nile) with a game wine and a default wine of type `kind`, each valid as
    /// told. `seed_prefix` lays out a complete `wine` prefix first; `bottle` is the CrossOver bottle setting.
    fn begin_on(
        platform: Platform,
        kind: &str,
        game_valid: bool,
        default_valid: bool,
        seed_prefix: bool,
        bottle: &str,
    ) -> Run {
        begin_listed(
            platform,
            kind,
            game_valid,
            default_valid,
            seed_prefix,
            bottle,
            false,
        )
    }

    /// `begin_on`, with `app1` already listed in the prefix's `installed_games` when `listed`.
    fn begin_listed(
        platform: Platform,
        kind: &str,
        game_valid: bool,
        default_valid: bool,
        seed_prefix: bool,
        bottle: &str,
        listed: bool,
    ) -> Run {
        let home = FakeHome::new("wine-begin-");
        let root = home.root().to_string_lossy().replace('\\', "/");
        let prefix = PathBuf::from(format!("{root}/Games/Prefix"));
        if seed_prefix {
            for dir in ["dosdevices", "drive_c"] {
                std::fs::create_dir_all(prefix.join(dir)).unwrap();
            }
            for file in ["system.reg", "user.reg", "userdef.reg"] {
                std::fs::write(prefix.join(file), "").unwrap();
            }
        }
        if listed {
            std::fs::create_dir_all(&prefix).unwrap();
            std::fs::write(prefix.join("installed_games"), "[\"app1\"]").unwrap();
        }
        let (ctx, runner) = ctx_on(&home, platform);
        let host = WineHost::default();
        let game = wine_in(&root, "Game Wine", "wine", kind);
        let default = wine_in(&root, "Default Wine", "default", kind);
        let mut deps = ScriptedPrepareDeps::new(&ctx, &host);
        deps.wine_validity.insert(game.name.clone(), game_valid);
        deps.wine_validity
            .insert(default.name.clone(), default_valid);
        deps.default_wine = Some(default);
        let args: PrepareWineBeginArgs = serde_json::from_value(json!({
            "runner": "nile",
            "appName": "app1",
            "title": "A Game",
            "canRunOffline": true,
            "storedSettings": {
                "wineVersion": game,
                "winePrefix": format!("{root}/Games/Prefix"),
                "wineCrossoverBottle": bottle,
            },
        }))
        .unwrap();
        let reply = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(prepare_wine_begin(&ctx, &deps, args, &host))
            .unwrap();
        Run {
            reply,
            calls: deps.calls(),
            spawns: runner.spawns().len(),
            prefix_exists: prefix.exists(),
            root,
        }
    }

    /// The both-invalid answer: no reason, no prefix update, no settings, no log line.
    fn stopped() -> PrepareWineBeginReply {
        PrepareWineBeginReply {
            success: false,
            failure_reason: None,
            prefix_updated: false,
            updated_folder: None,
            settings: None,
            log: vec![],
        }
    }

    /// The calls of a step stopped at the wine check: the launch settings, then the game wine's and the default
    /// wine's validity, and nothing after them.
    const STOPPED_CALLS: [&str; 3] = [
        "launch-settings",
        "wine-valid Game Wine",
        "wine-valid Default Wine",
    ];

    /// The calls by kind, with the wine a validity check named.
    fn kinds(calls: &[Call]) -> Vec<String> {
        calls
            .iter()
            .map(|call| match call {
                Call::LaunchSettings(..) => "launch-settings".to_string(),
                Call::WineValid(wine) => format!("wine-valid {}", wine.name),
                Call::WinetricksInstalled(..) => "winetricks-installed".to_string(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn an_invalid_game_wine_stops_the_step_when_the_default_is_valid() {
        let run = begin_on(Platform::Linux, "wine", false, true, false, "");
        assert_eq!(run.reply, stopped());
        assert_eq!(kinds(&run.calls), STOPPED_CALLS);
        assert_eq!(run.spawns, 0, "the step spawned");
        assert!(!run.prefix_exists, "the step made the prefix folder");
    }

    /// The guard of the both-invalid path, against the same `stopped()` answer and `STOPPED_CALLS` the
    /// invalid-game-wine test holds, so the two answers are the same one.
    #[test]
    fn both_invalid_wines_stop_the_step_with_the_same_answer() {
        let run = begin_on(Platform::Linux, "wine", false, false, false, "");
        assert_eq!(run.reply, stopped());
        assert_eq!(kinds(&run.calls), STOPPED_CALLS);
        assert_eq!(run.spawns, 0, "the step spawned");
        assert!(!run.prefix_exists, "the step made the prefix folder");
    }

    #[test]
    fn a_valid_game_wine_goes_on_and_never_asks_the_default() {
        let run = begin_on(Platform::Linux, "wine", true, true, true, "");
        assert!(run.reply.success, "{:?}", run.reply);
        assert_eq!(
            kinds(&run.calls),
            [
                "launch-settings",
                "wine-valid Game Wine",
                "winetricks-installed"
            ]
        );
        assert_eq!(run.spawns, 0, "the step spawned");
    }

    #[test]
    fn a_prefix_that_gained_the_game_is_named_in_the_reply() {
        let run = begin_on(Platform::Linux, "wine", true, true, true, "");
        assert!(run.reply.prefix_updated, "{:?}", run.reply);
        assert_eq!(
            run.reply.updated_folder,
            Some(UpdatedFolder {
                path: format!("{}/Games/Prefix", run.root),
                crossover_bottle: None,
            })
        );
        let json = serde_json::to_value(&run.reply).unwrap();
        let folder = json["updatedFolder"].as_object().expect("updatedFolder");
        assert_eq!(folder.len(), 1, "{folder:?}");
        assert!(folder.contains_key("path"));
    }

    #[test]
    fn a_prefix_that_already_lists_the_game_names_no_folder() {
        let run = begin_listed(Platform::Linux, "wine", true, true, true, "", true);
        assert!(run.reply.success, "{:?}", run.reply);
        assert!(!run.reply.prefix_updated);
        assert_eq!(run.reply.updated_folder, None);
        let json = serde_json::to_value(&run.reply).unwrap();
        assert!(json.get("updatedFolder").is_none(), "{json}");
    }

    #[test]
    fn a_crossover_updated_folder_serialises_with_the_bottle_name() {
        let folder = UpdatedFolder {
            path: "/b/Bottle1".to_string(),
            crossover_bottle: Some("Bottle1".to_string()),
        };
        assert_eq!(
            serde_json::to_string(&folder).unwrap(),
            r#"{"path":"/b/Bottle1","crossoverBottle":"Bottle1"}"#
        );
    }

    #[test]
    fn a_crossover_game_wine_that_is_invalid_stops_before_the_bottle_check() {
        let run = begin_on(Platform::Mac, "crossover", false, true, false, "Bottle1");
        assert_eq!(run.reply, stopped(), "not the bottle reason");
        assert_eq!(kinds(&run.calls), STOPPED_CALLS);
        assert_eq!(run.spawns, 0, "the step spawned");
    }
}
