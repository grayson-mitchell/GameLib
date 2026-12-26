//! `prepareLaunch` (`launcher.ts`): what a store manager runs before it builds its game command. It decides
//! offline mode, writes the opening of the game's launch log (the game, whether it is native, where it is
//! installed, the system information, the settings and the anti-cheat status), and on Linux finds the
//! MangoHud, GameMode and Gamescope wrappers and fetches the umu runtime.
//!
//! D-30 interim: the per-game log is written by the TypeScript `LogWriter`, the only writer and rotator of
//! it until 88.3. This step therefore returns its log lines as data, `{ level, parts }`, in the order the TS
//! wrote them; every part is exactly the value the TS passed to `logWriter.logInfo` or `logWarning`, so the
//! writer formats it identically. Lines that went to the app's own log (the gamescope warning, the Epic
//! status lines) go to the engine log as fixed text.
//!
//! Discord presence is never constructed: the operator decision of 2026-11-17 (the 82 amendment, `discord-rpc-dropped`
//! in `golden/prepare_launch/deltas.json`) deletes the TS client rather than porting it, so the reply carries no
//! `rpcClient`.
//!
//! The facts only the TypeScript has arrive as arguments ([`PrepareLaunchArgs`]): whether the game is native,
//! whether the legendary store's session has expired, the install path (the folder name for a sideload), the
//! third-party app that manages it and its Epic namespace. The process facts the shell read arrive as
//! [`PrepareHost`].

use gamelib_engine::ctx::Platform;
use gamelib_knownfix::types::Runner;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use gamelib_wine::wine_cmd::WineHost;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use super::deps::PrepareDeps;
use super::settings_log::{filter_game_settings_for_log, js_truthy};
use crate::builders::gamescope::{build_gamescope_command, GamescopeSettings};
use crate::builders::mangohud::MangoHudMode;
use crate::builders::wrappers::{check_wrapper_options, WrapperVariable};
use crate::ctx::LaunchCtx;

/// A runner name, one of the closed set of five.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunnerArg(pub Runner);

impl<'de> Deserialize<'de> for RunnerArg {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<RunnerArg, D::Error> {
        let name = String::deserialize(deserializer)?;
        Runner::parse(&name)
            .map(RunnerArg)
            .ok_or_else(|| serde::de::Error::custom("unknown runner"))
    }
}

/// What `prepare_launch` is told about the game. Strict: an unknown key is a bad argument.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareLaunchArgs {
    /// The merged `GameSettings` of the game (a JSON object).
    pub settings: Value,
    pub runner: RunnerArg,
    pub app_name: String,
    pub title: String,
    /// `Boolean(gameInfo.canRunOffline)`.
    #[serde(default)]
    pub can_run_offline: bool,
    /// `gameInfo.thirdPartyManagedApp`: the app that manages the game, when one does.
    #[serde(default)]
    pub third_party_managed_app: Option<String>,
    /// `gameInfo.install.install_path`, or the folder name of a sideload; `None` when the game info has none.
    #[serde(default)]
    pub install_path: Option<String>,
    /// `game.isNative()`.
    #[serde(default)]
    pub is_native: bool,
    /// Whether the legendary store's session has expired (the probe's latch, read once by the TS).
    #[serde(default)]
    pub store_expired: bool,
    /// The Epic namespace of a legendary game, for the anti-cheat lookup.
    #[serde(default)]
    pub namespace: Option<String>,
}

/// The facts of the running process the shell read and hands the crate, which reads no environment variable
/// of its own: the wine host (the `PATH`, the process environment) and the four environment constants
/// `launcher.ts` imports.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareHost {
    #[serde(default)]
    pub wine: WineHost,
    /// `isSteamDeckGameMode`.
    #[serde(default)]
    pub steam_deck_game_mode: bool,
    /// `isSteamDeck` when it is true for a reason other than game mode (the desktop mode); game mode always
    /// counts.
    #[serde(default)]
    pub steam_deck: bool,
    /// `isFlatpak`.
    #[serde(default)]
    pub flatpak: bool,
    /// `flatpakRuntimeVersion`.
    #[serde(default)]
    pub flatpak_runtime_version: String,
}

impl PrepareHost {
    fn steam_deck(&self) -> bool {
        self.steam_deck || self.steam_deck_game_mode
    }
}

/// One line of the game's launch log: `logWriter.logInfo(...parts)` or `logWriter.logWarning(...parts)`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LogEntry {
    pub level: &'static str,
    pub parts: Vec<Value>,
}

/// `LaunchPreperationResult`, with the log lines this step wrote.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareLaunchReply {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mango_hud_command: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_mode_bin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_scope_command: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offline_mode: Option<bool>,
    /// The per-game log lines, in the order the TS wrote them.
    pub log: Vec<LogEntry>,
}

impl PrepareLaunchReply {
    /// The reply without its log: the shape of the golden's `result.json` (the TS reply).
    pub fn result_value(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Some(fields) = value.as_object_mut() {
            fields.remove("log");
        }
        value
    }
}

/// `resolveEpicOfflineMode` (`storeManagers/legendary/epicOfflineMode.ts`) as the TS applied it through the
/// runner's launch hook (only the legendary hook has one): offline mode is never turned off, and an expired
/// store session turns it on for a legendary game that can run offline.
pub fn resolve_epic_offline_mode(
    offline_mode: bool,
    runner: Runner,
    can_run_offline: bool,
    store_expired: bool,
) -> bool {
    offline_mode || (runner == Runner::Legendary && can_run_offline && store_expired)
}

fn entry(level: &'static str, parts: Vec<Value>) -> LogEntry {
    LogEntry { level, parts }
}

fn info(parts: Vec<Value>) -> LogEntry {
    entry("info", parts)
}

/// `String(value)` for the values an anti-cheat entry holds (`${info.status}`, `${info.anticheats}`): an array
/// joins its elements with `,` (a `null` one is empty), a string is itself.
fn js_to_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(js_to_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
        other => other.to_string(),
    }
}

fn settings_flag(settings: &Value, key: &str) -> bool {
    settings.get(key).is_some_and(js_truthy)
}

/// The text of a non-empty string field.
fn settings_text<'a>(settings: &'a Value, key: &str) -> Option<&'a str> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// `prepareLaunch`: the reply and the log lines of one launch's preparation. `Err` is only gamescope
/// additional options that are not text (Linux): the TS split them with shlex, which read the value with
/// `charAt` and threw. Every other gamescope field is read as the TS read it, so a number or `null` there costs at
/// most that flag. A wrapper command's arguments, or gamescope's additional options, that do not split into words
/// are a refusal (`success` false) that names the setting (quick 261129-adw), where the TS let shlex's own error
/// escape.
pub async fn prepare_launch(
    ctx: &LaunchCtx,
    deps: &dyn PrepareDeps,
    args: PrepareLaunchArgs,
    host: &PrepareHost,
) -> Result<PrepareLaunchReply, String> {
    let platform = ctx.engine.platform;
    let runner = args.runner.0;
    let settings = &args.settings;
    let mut log: Vec<LogEntry> = Vec::new();

    let mut offline_mode = settings_flag(settings, "offlineMode") || !ctx.engine.is_online();
    if !offline_mode && runner == Runner::Legendary {
        offline_mode = deps.epic_service_offline().await;
    }

    // R8 (Phase 49): an expired Epic store goes offline for games that can run offline. The flag is read once,
    // here (it arrives as an argument), so a probe that latches it after this point only affects the next launch.
    offline_mode = resolve_epic_offline_mode(
        offline_mode,
        runner,
        args.can_run_offline,
        args.store_expired,
    );

    // Check if the game needs an internet connection.
    if !args.can_run_offline && offline_mode {
        log.push(entry(
            "warning",
            vec![json!(
                "Offline Mode is on but the game does not allow offline mode explicitly."
            )],
        ));
    }

    log.push(info(vec![json!([
        "Launching",
        format!("\"{}\" ({})", args.title, runner.as_str())
    ])]));
    log.push(info(vec![json!(["Native?", args.is_native])]));

    if args
        .third_party_managed_app
        .as_deref()
        .is_some_and(|app| !app.is_empty())
    {
        if platform != Platform::Windows {
            let mut prefix_or_bottle_folder =
                settings_text(settings, "winePrefix").map(str::to_string);
            let crossover = settings
                .get("wineVersion")
                .and_then(|wine| wine.get("type"))
                .and_then(Value::as_str)
                == Some("crossover");
            if platform == Platform::Mac && crossover {
                prefix_or_bottle_folder =
                    match serde_json::from_value::<GameSettingsView>(settings.clone()) {
                        Ok(view) => deps.crossover_bottle_folder(view).await,
                        Err(_) => None,
                    };
            }
            if let Some(folder) = prefix_or_bottle_folder.filter(|folder| !folder.is_empty()) {
                log.push(info(vec![json!(["Installed in:", folder])]));
            }
        }
        log.push(info(vec![json!([
            "Managed by a third-party app:",
            args.third_party_managed_app,
            "\n\n"
        ])]));
    } else {
        log.push(info(vec![json!([
            "Installed in:",
            args.install_path,
            "\n\n"
        ])]));
    }

    let system_info = deps.system_info_text().await.map_or_else(
        || "System information could not be read.".to_string(),
        |text| format!("\n{text}\n\n"),
    );
    log.push(info(vec![json!(["System Info:", system_info])]));

    let steam_deck = host.steam_deck();
    let stored_at = ctx
        .engine
        .paths
        .app_folder
        .join("GamesConfig")
        .join(format!("{}.json", args.app_name));
    log.push(info(vec![json!([
        "Game Settings:",
        filter_game_settings_for_log(settings, platform, !args.is_native, steam_deck),
        "\n",
        format!("Stored at: {}", stored_at.to_string_lossy()),
        "\n\n"
    ])]));

    let anticheat = deps.anticheat_info(args.namespace.clone()).await;
    let status = anticheat.get("status").filter(|status| js_truthy(status));
    log.push(info(vec![json!(status.map_or_else(
        String::new,
        |status| format!("Anticheat Status: {}", js_to_string(status))
    ))]));
    // An empty list, or one whose text is empty, writes the same empty entry as no list: the TS wrote
    // `Anticheats: ` with nothing after it, because an empty array is truthy. Quick 261203-nwz, the delta
    // `anticheat-empty-list-no-line` in `golden/prepare_launch/deltas.json`.
    let anticheats = anticheat
        .get("anticheats")
        .filter(|list| js_truthy(list))
        .map(js_to_string)
        .filter(|text| !text.is_empty());
    log.push(info(vec![json!([anticheats
        .map_or_else(String::new, |text| format!(
            "Anticheats: {text}\n\n"
        ))])]));

    let offline = Some(offline_mode);
    let failed = |reason: String, log: Vec<LogEntry>| PrepareLaunchReply {
        success: false,
        failure_reason: Some(reason),
        log,
        ..PrepareLaunchReply::default()
    };

    // A wrapper command whose arguments do not split would make `setupWrappers` reject, on every platform
    // and after the game's prefix work, with no hint of which row. Refuse it here, naming the row (quick
    // 261129-adw). A list that is absent, null or of another shape is not checked: `launch_setup_wrappers`
    // keeps answering `bad-args` for it, so this adds no new failure class.
    if let Some(options) = settings
        .get("wrapperOptions")
        .and_then(|list| serde_json::from_value::<Vec<WrapperVariable>>(list.clone()).ok())
    {
        if let Err(unreadable) = check_wrapper_options(&options) {
            return Ok(failed(unreadable.message(), log));
        }
    }

    // If we are not on Linux, we can return here.
    if platform != Platform::Linux {
        return Ok(PrepareLaunchReply {
            success: true,
            offline_mode: offline,
            log,
            ..PrepareLaunchReply::default()
        });
    }

    // Figure out where MangoHud, GameMode and Gamescope are, if they are enabled.
    let mut mango_hud_command: Vec<String> = Vec::new();
    let mut game_mode_bin: Option<String> = None;
    let mut game_scope_command: Vec<String> = Vec::new();
    if settings_flag(settings, "showMangohud") && !host.steam_deck_game_mode {
        let Some(bin) = deps.search_on_path("mangohud") else {
            let mut reason =
                "Mangohud is enabled, but `mangohud` executable could not be found on $PATH"
                    .to_string();
            if host.flatpak {
                reason = format!(
                    "{reason}. Make sure to install Mangohud's flatpak package with runtime {} and restart GameLib.",
                    host.flatpak_runtime_version
                );
            }
            return Ok(failed(reason, log));
        };
        mango_hud_command = vec![bin, "--dlsym".to_string()];
    }

    if settings_flag(settings, "useGameMode") {
        game_mode_bin = deps.search_on_path("gamemoderun");
        if game_mode_bin.is_none() {
            return Ok(failed(
                "GameMode is enabled, but `gamemoderun` executable could not be found on $PATH"
                    .to_string(),
                log,
            ));
        }
    }

    let gamescope = settings.get("gamescope").filter(|group| js_truthy(group));
    let gamescope_on = |key: &str| gamescope.is_some_and(|group| settings_flag(group, key));
    if (gamescope_on("enableLimiter") || gamescope_on("enableUpscaling"))
        && !host.steam_deck_game_mode
    {
        match deps.search_on_path("gamescope") {
            None => {
                let mut warning =
                    "Gamescope is enabled, but `gamescope` executable could not be found on $PATH"
                        .to_string();
                if host.flatpak {
                    warning = format!(
                        "{warning}. Make sure to install Gamescope's flatpak package with runtime {}",
                        host.flatpak_runtime_version
                    );
                }
                if let Some(app_log) = &ctx.engine.log {
                    app_log.warn(&warning);
                }
            }
            Some(bin) => {
                // Gamescope does not provide a version option; the --help text decides.
                let help = deps.gamescope_help(bin.clone()).await;
                let group: GamescopeSettings =
                    serde_json::from_value(gamescope.cloned().unwrap_or(Value::Null))
                        .map_err(|_| "the gamescope additional options are not text".to_string())?;
                game_scope_command = match build_gamescope_command(
                    &bin,
                    &group,
                    &help,
                    settings_flag(settings, "showMangohud"),
                ) {
                    Ok(command) => command,
                    // Additional options that do not split: a refusal naming the setting (quick 261129-adw).
                    Err(unreadable) => return Ok(failed(unreadable.message(), log)),
                };
            }
        }
    }

    // Only a game that is really wrapped in MangoHud: inside gamescope its own option shows the overlay, and
    // `setup_wrappers` leaves this command out.
    if game_scope_command.is_empty() {
        if let Some(bin) = mango_hud_command.first().cloned() {
            match deps.mangohud_mode(bin.clone()).await {
                MangoHudMode::Dlsym => {}
                MangoHudMode::Plain => {
                    mango_hud_command = vec![bin];
                    log.push(entry(
                        "warning",
                        vec![json!(
                            "The installed MangoHud does not work with `--dlsym`, so it is started without it. The overlay may not show in some OpenGL games."
                        )],
                    ));
                }
                MangoHudMode::Broken => {
                    mango_hud_command.clear();
                    log.push(entry(
                        "warning",
                        vec![json!(
                            "Mangohud is enabled, but the installed MangoHud cannot start a program. The game is started without it."
                        )],
                    ));
                }
            }
        }
    }

    if umu_supported(settings)
        && ctx.engine.is_online()
        && !deps.runtime_is_installed("umu").await
        && deps.umu_path_is_default()
    {
        deps.runtime_download("umu").await;
    }

    Ok(PrepareLaunchReply {
        success: true,
        mango_hud_command: Some(mango_hud_command),
        game_mode_bin,
        game_scope_command: Some(game_scope_command),
        offline_mode: offline,
        log,
        ..PrepareLaunchReply::default()
    })
}

/// `isUmuSupported(deps, settings, false)` on Linux: a Proton game that has not disabled umu (only a literal
/// `true` does). The umu runtime's own presence is not asked (`checkUmuInstalled` is false).
fn umu_supported(settings: &Value) -> bool {
    let proton = settings
        .get("wineVersion")
        .and_then(|wine| wine.get("type"))
        .and_then(Value::as_str)
        == Some("proton");
    proton && settings.get("disableUMU") != Some(&Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expired_store_only_turns_offline_mode_on_for_a_legendary_game_that_can_run_offline() {
        use Runner::{Gog, Legendary, Sideload};
        // Never turned off.
        for runner in [Legendary, Gog] {
            for expired in [false, true] {
                assert!(resolve_epic_offline_mode(true, runner, false, expired));
                assert!(resolve_epic_offline_mode(true, runner, true, expired));
            }
        }
        assert!(resolve_epic_offline_mode(false, Legendary, true, true));
        assert!(!resolve_epic_offline_mode(false, Legendary, false, true));
        assert!(!resolve_epic_offline_mode(false, Legendary, true, false));
        for runner in [Gog, Sideload] {
            assert!(!resolve_epic_offline_mode(false, runner, true, true));
        }
    }

    #[test]
    fn an_anticheat_value_is_stringified_as_javascript_does() {
        assert_eq!(
            js_to_string(&json!(["Easy Anti-Cheat", "BattlEye"])),
            "Easy Anti-Cheat,BattlEye"
        );
        // An empty list's text is empty, which is why `prepare_launch` writes no Anticheats text for it (quick
        // 261203-nwz).
        assert_eq!(js_to_string(&json!([])), "");
        assert_eq!(
            js_to_string(&json!([null, "a", ["b", "c"], 1, true])),
            ",a,b,c,1,true"
        );
        assert_eq!(js_to_string(&json!("Working")), "Working");
        assert_eq!(js_to_string(&json!({"a": 1})), "[object Object]");
    }

    #[test]
    fn the_arguments_are_strict_and_the_runner_is_one_of_five() {
        let ok = json!({"settings": {}, "runner": "gog", "appName": "a", "title": "T"});
        assert!(serde_json::from_value::<PrepareLaunchArgs>(ok.clone()).is_ok());
        for bad in [
            json!({"settings": {}, "runner": "epic", "appName": "a", "title": "T"}),
            json!({"settings": {}, "runner": "gog", "appName": "a", "title": "T", "extra": 1}),
            json!({"settings": {}, "runner": "gog", "title": "T"}),
        ] {
            assert!(serde_json::from_value::<PrepareLaunchArgs>(bad).is_err());
        }
        assert!(serde_json::from_value::<PrepareHost>(json!({"unknownFact": 1})).is_err());
        let host: PrepareHost = serde_json::from_value(json!({"steamDeckGameMode": true})).unwrap();
        assert!(host.steam_deck());
    }

    #[test]
    fn a_reply_serialises_to_the_ts_shape_without_its_log() {
        let reply = PrepareLaunchReply {
            success: false,
            failure_reason: Some("why".to_string()),
            log: vec![info(vec![json!("x")])],
            ..PrepareLaunchReply::default()
        };
        assert_eq!(
            reply.result_value(),
            json!({"success": false, "failureReason": "why"})
        );
        let full = PrepareLaunchReply {
            success: true,
            mango_hud_command: Some(vec!["/m".into(), "--dlsym".into()]),
            game_mode_bin: Some("/g".into()),
            game_scope_command: Some(vec![]),
            offline_mode: Some(false),
            ..PrepareLaunchReply::default()
        };
        assert_eq!(
            full.result_value(),
            json!({"success": true, "mangoHudCommand": ["/m", "--dlsym"], "gameModeBin": "/g",
                   "gameScopeCommand": [], "offlineMode": false})
        );
    }

    use std::sync::Arc;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::process::SpecOutput;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths};
    use gamelib_engine::testing::ScriptedSpecRunner;
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;
    use gamelib_wine::wine_cmd::WineHost;

    use super::super::deps::testing::ScriptedPrepareDeps;

    const GAMESCOPE_QUOTE: &str = "The Gamescope additional options have an unterminated quote. Fix them in the game's settings, under Gamescope, and launch again.";

    /// A context over a fake home on `platform` whose spawn runner answers only `gamescope --help`, so no
    /// real process starts.
    fn ctx_on(home: &FakeHome, platform: Platform) -> LaunchCtx {
        let root = home.root().to_path_buf();
        let help = SpecOutput {
            code: Some(0),
            stderr: "usage ... -F, --filter ...".into(),
            ..SpecOutput::default()
        };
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
            .with_proc(Arc::new(ScriptedSpecRunner::new(Vec::new()).on(
                "/usr/bin/gamescope",
                &["--help"],
                help,
            ))),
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
        LaunchCtx::new(engine, knownfix, wine, info)
    }

    fn prepare_on(platform: Platform, settings: Value) -> PrepareLaunchReply {
        prepare_with(platform, settings, Value::Null)
    }

    /// `prepare_on` with the anti-cheat info the lookup answers.
    fn prepare_with(platform: Platform, settings: Value, anticheat: Value) -> PrepareLaunchReply {
        prepare_mango(platform, settings, anticheat, MangoHudMode::Dlsym)
    }

    /// `prepare_with` over a MangoHud that works the way `mangohud` says.
    fn prepare_mango(
        platform: Platform,
        settings: Value,
        anticheat: Value,
        mangohud: MangoHudMode,
    ) -> PrepareLaunchReply {
        let home = FakeHome::new("prepare-launch-");
        let ctx = ctx_on(&home, platform);
        let host = WineHost::default();
        let mut deps = ScriptedPrepareDeps::new(&ctx, &host);
        deps.anticheat = anticheat;
        deps.mangohud = mangohud;
        deps.executables
            .insert("mangohud".into(), Some("/usr/bin/mangohud".into()));
        deps.executables
            .insert("gamescope".into(), Some("/usr/bin/gamescope".into()));
        let args: PrepareLaunchArgs = serde_json::from_value(json!({
            "settings": settings,
            "runner": "gog",
            "appName": "app1",
            "title": "A Game",
            "canRunOffline": true,
            "isNative": true,
            "storeExpired": false,
            "installPath": "/games/a",
        }))
        .unwrap();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(prepare_launch(&ctx, &deps, args, &PrepareHost::default()))
            .unwrap()
    }

    /// The last two log entries of a reply, as JSON: on a non-Linux platform with no wrapper, the anti-cheat status
    /// entry and then the anticheats entry.
    fn last_two_entries(reply: &PrepareLaunchReply) -> (Value, Value) {
        let log = serde_json::to_value(&reply.log).unwrap();
        let log = log.as_array().unwrap();
        assert!(log.len() >= 2, "{log:?}");
        (log[log.len() - 2].clone(), log[log.len() - 1].clone())
    }

    #[test]
    fn an_empty_anticheat_list_writes_the_same_empty_entry_as_no_list() {
        let empty = json!({"level": "info", "parts": [[""]]});
        for list in [json!([]), json!([""]), json!([null])] {
            let reply = prepare_with(
                Platform::Mac,
                json!({}),
                json!({"status": "Supported", "anticheats": list}),
            );
            assert!(reply.success, "{:?}", reply.failure_reason);
            let (status, anticheats) = last_two_entries(&reply);
            assert_eq!(anticheats, empty, "the list {list}");
            assert_eq!(
                status,
                json!({"level": "info", "parts": ["Anticheat Status: Supported"]}),
                "the list {list}"
            );
        }
        let reply = prepare_with(Platform::Mac, json!({}), Value::Null);
        assert_eq!(last_two_entries(&reply).1, empty);
    }

    #[test]
    fn a_named_anticheat_list_still_writes_its_line() {
        let reply = prepare_with(
            Platform::Mac,
            json!({}),
            json!({"status": "Broken", "anticheats": ["Easy Anti-Cheat", "BattlEye"]}),
        );
        let (status, anticheats) = last_two_entries(&reply);
        assert_eq!(
            anticheats,
            json!({"level": "info", "parts": [["Anticheats: Easy Anti-Cheat,BattlEye\n\n"]]})
        );
        assert_eq!(
            status,
            json!({"level": "info", "parts": ["Anticheat Status: Broken"]})
        );
    }

    #[test]
    fn a_mangohud_that_does_not_work_never_stops_the_game() {
        let run = |mode, settings| prepare_mango(Platform::Linux, settings, Value::Null, mode);
        let warnings =
            |reply: &PrepareLaunchReply| reply.log.iter().filter(|e| e.level == "warning").count();
        for (mode, command, warned) in [
            (MangoHudMode::Dlsym, vec!["/usr/bin/mangohud", "--dlsym"], 0),
            (MangoHudMode::Plain, vec!["/usr/bin/mangohud"], 1),
            (MangoHudMode::Broken, vec![], 1),
        ] {
            let reply = run(mode, json!({"showMangohud": true}));
            assert!(reply.success);
            let command: Vec<String> = command.into_iter().map(String::from).collect();
            assert_eq!(reply.mango_hud_command, Some(command), "{mode:?}");
            assert_eq!(warnings(&reply), warned, "{mode:?}");
        }
        // Switched off, or shown by gamescope itself: MangoHud's state is no matter of this launch.
        let off = run(MangoHudMode::Broken, json!({"showMangohud": false}));
        assert_eq!(
            (off.mango_hud_command.as_deref(), warnings(&off)),
            (Some(&[][..]), 0)
        );
        let mut settings = gamescope_settings("");
        settings["showMangohud"] = json!(true);
        assert_eq!(warnings(&run(MangoHudMode::Broken, settings)), 0);
    }

    fn gamescope_settings(options: &str) -> Value {
        json!({"gamescope": {
            "enableLimiter": true,
            "fpsLimiter": "60",
            "additionalOptions": options,
        }})
    }

    #[test]
    fn gamescope_options_that_do_not_split_refuse_the_launch_naming_the_setting() {
        let reply = prepare_on(Platform::Linux, gamescope_settings("--foo \"bar"));
        assert!(!reply.success);
        assert_eq!(reply.failure_reason.as_deref(), Some(GAMESCOPE_QUOTE));
        assert_eq!(reply.game_scope_command, None);
        assert!(!reply.log.is_empty());
        assert!(!GAMESCOPE_QUOTE.contains("--foo"));
    }

    #[test]
    fn gamescope_options_that_split_still_launch() {
        let reply = prepare_on(Platform::Linux, gamescope_settings("--foo \"bar baz\""));
        assert!(reply.success, "{:?}", reply.failure_reason);
        assert_eq!(
            reply.game_scope_command,
            Some(
                ["/usr/bin/gamescope", "-r", "60", "--foo", "bar baz", "--"]
                    .map(String::from)
                    .to_vec()
            )
        );
    }

    #[test]
    fn a_wrapper_argument_that_does_not_split_refuses_the_launch_before_the_non_linux_return() {
        let reply = prepare_on(
            Platform::Mac,
            json!({"wrapperOptions": [{"exe": "env", "args": "FOO=\"a b"}]}),
        );
        assert!(!reply.success);
        assert_eq!(
            reply.failure_reason.as_deref(),
            Some("The arguments of wrapper command 1 have an unterminated quote. Fix them in the game's settings, under Wrapper command, and launch again.")
        );
    }
}
