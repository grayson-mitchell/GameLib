//! Argument decoders for the in-process ops that kept a Rust caller after their `rustInvoke` channel was retired (98-13).
//!
//! Each struct below was generated into `ipc_contract.rs` from the channel's strict zod tuple while the sidecar could still
//! send the channel. The sidecar no longer can (the constant, schema and shell arm are gone, so a compromised sidecar cannot
//! reach the op), but the native handlers (`store_embed_native`, `game_native`, `app_shell_native`, `connectivity_native`,
//! `native_router`, the runner dispatchers' decode tables, the sideload recents seam and, since 98.1-09, `tray` for
//! `tray_set_icon`, `settings_native` for `settings_set` and, since 98.1-10, `info_dispatch` for `info_crossover_rating_map`,
//! which `compat_native` calls, and since 98.1-13 `wine_dispatch` for the two run-command ops and, since 98.1-14, its tool call and the GOG offline-installer check that follows it, and, since 98.1-15, `shortcuts_dispatch` for the
//! exist, Add to Steam and is-added ops, which `shortcuts_native` calls, since 98.2-23 the four cache ops `clear_cache_native` calls, since 98.2-11 the uninstall ops `uninstall_native` calls, since 98.2-13 the three runner imports, the GOG executable and product API, the Epic status check and the shortcuts add that `import_native`, `shortcuts_native` and `runner_misc_native` call, and, since 98.2-16, the refresh ops' bodies `refresh_native` calls (two Steam, one each for Epic, GOG and Amazon), since 98.2-20 the three runner moves and the two Steam helper ops `move_native` calls, since 98.2-22 the four update-list ops `updates_native` calls, and, since 98.2-02, `launch_dispatch` for the Wine check
//! before launch, which `steambridge_dispatch` calls) still call the same ops in process
//! and keep their decode. The bodies are the generated ones, unchanged, so the refusals and their fixed texts are exactly
//! what they were. Nothing here is generated: a change is a hand edit, and a struct goes when its last in-process caller does.
//!
//! `dead_code` is allowed for the same reason `ipc_contract.rs` allows it: a decode reads every member it validates, but a
//! caller reads only the ones it needs.
#![allow(dead_code)]

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone)]
pub(crate) struct ClipboardWriteTextArgs {
    pub(crate) text: String,
}

impl ClipboardWriteTextArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let text = serde_json::from_value(
            args.first()
                .ok_or_else(|| "clipboard_write_text:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "clipboard_write_text:bad-args".to_string())?;
        Ok(Self { text })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DialogOpenArgs {
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(rename = "defaultPath")]
    #[serde(default)]
    pub(crate) default_path: Option<String>,
    #[serde(default)]
    pub(crate) properties: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) filters: Option<Vec<DialogOpenArgsFiltersItem>>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DialogOpenArgsFiltersItem {
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(default)]
    pub(crate) extensions: Option<Vec<String>>,
}

impl DialogOpenArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "dialog_open:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "dialog_open:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct EngineSetOnlineArgs {
    pub(crate) status: EngineSetOnlineArgsStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum EngineSetOnlineArgsStatus {
    #[serde(rename = "online")]
    Online,
    #[serde(rename = "offline")]
    Offline,
    #[serde(rename = "unknown")]
    Unknown,
}

impl EngineSetOnlineArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "engine_set_online:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "engine_set_online:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteambridgeDialogDisplayedArgs {
    #[serde(rename = "ackId")]
    pub(crate) ack_id: String,
}

impl SteambridgeDialogDisplayedArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steambridge_dialog_displayed:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steambridge_dialog_displayed:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoRecentRemoveArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
}

impl InfoRecentRemoveArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_recent_remove:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "info_recent_remove:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct InfoOverridesGetAllArgs;

impl InfoOverridesGetAllArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoOverridesSetArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "overrideData")]
    pub(crate) override_data: InfoOverridesSetArgsOverrideData,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoOverridesSetArgsOverrideData {
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(default)]
    pub(crate) art_cover: Option<String>,
    #[serde(default)]
    pub(crate) art_square: Option<String>,
}

impl InfoOverridesSetArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_overrides_set:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "info_overrides_set:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoOverridesAttachArgs {
    #[serde(rename = "gameInfo")]
    pub(crate) game_info: Value,
}

impl InfoOverridesAttachArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_overrides_attach:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "info_overrides_attach:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct StoreEmbedOpenArgs {
    pub(crate) url: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    #[serde(rename = "storeKey")]
    pub(crate) store_key: String,
    #[serde(rename = "homeUrl")]
    #[serde(default)]
    pub(crate) home_url: Option<String>,
}

impl StoreEmbedOpenArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let obj = args
            .first()
            .and_then(Value::as_object)
            .ok_or_else(|| "store_embed_open:bad-args".to_string())?;
        let url: String = serde_json::from_value(obj.get("url").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_open:bad-args:url".to_string())?;
        let x: f64 = serde_json::from_value(obj.get("x").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_open:bad-args:x".to_string())?;
        let y: f64 = serde_json::from_value(obj.get("y").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_open:bad-args:y".to_string())?;
        let w: f64 = serde_json::from_value(obj.get("w").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_open:bad-args:w".to_string())?;
        let h: f64 = serde_json::from_value(obj.get("h").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_open:bad-args:h".to_string())?;
        let store_key: String =
            serde_json::from_value(obj.get("storeKey").cloned().unwrap_or(Value::Null))
                .map_err(|_| "store_embed_open:bad-args:storeKey".to_string())?;
        let home_url: Option<String> =
            serde_json::from_value(obj.get("homeUrl").cloned().unwrap_or(Value::Null))
                .map_err(|_| "store_embed_open:bad-args:homeUrl".to_string())?;
        Ok(Self {
            url,
            x,
            y,
            w,
            h,
            store_key,
            home_url,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct StoreEmbedSetBoundsArgs {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

impl StoreEmbedSetBoundsArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let obj = args
            .first()
            .and_then(Value::as_object)
            .ok_or_else(|| "store_embed_set_bounds:bad-args".to_string())?;
        let x: f64 = serde_json::from_value(obj.get("x").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_set_bounds:bad-args:x".to_string())?;
        let y: f64 = serde_json::from_value(obj.get("y").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_set_bounds:bad-args:y".to_string())?;
        let w: f64 = serde_json::from_value(obj.get("w").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_set_bounds:bad-args:w".to_string())?;
        let h: f64 = serde_json::from_value(obj.get("h").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_set_bounds:bad-args:h".to_string())?;
        Ok(Self { x, y, w, h })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedHideArgs;

impl StoreEmbedHideArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedShowArgs;

impl StoreEmbedShowArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedCloseArgs;

impl StoreEmbedCloseArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedTakeNavEventsArgs;

impl StoreEmbedTakeNavEventsArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedBackArgs;

impl StoreEmbedBackArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedForwardArgs;

impl StoreEmbedForwardArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StoreEmbedReloadArgs;

impl StoreEmbedReloadArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct StoreEmbedNavigateArgs {
    pub(crate) url: String,
}

impl StoreEmbedNavigateArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let obj = args
            .first()
            .and_then(Value::as_object)
            .ok_or_else(|| "store_embed_navigate:bad-args".to_string())?;
        let url: String = serde_json::from_value(obj.get("url").cloned().unwrap_or(Value::Null))
            .map_err(|_| "store_embed_navigate:bad-args:url".to_string())?;
        Ok(Self { url })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogChangePinnedStatusArgs {
    pub(crate) app_name: String,
    pub(crate) status: bool,
}

impl GogChangePinnedStatusArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_change_pinned_status:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_change_pinned_status:bad-args".to_string())?;
        let status = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "gog_change_pinned_status:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_change_pinned_status:bad-args".to_string())?;
        Ok(Self { app_name, status })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogExtraInfoArgs {
    pub(crate) app_name: String,
}

impl GogExtraInfoArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_extra_info:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_extra_info:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogLaunchOptionsArgs {
    pub(crate) app_name: String,
}

impl GogLaunchOptionsArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_launch_options:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_launch_options:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogPresenceSettingChangedArgs {
    pub(crate) disabled: bool,
}

impl GogPresenceSettingChangedArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let disabled = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_presence_setting_changed:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_presence_setting_changed:bad-args".to_string())?;
        Ok(Self { disabled })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryChangeInstallPathArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "newPath")]
    pub(crate) new_path: String,
}

impl LegendaryChangeInstallPathArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_change_install_path:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_change_install_path:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryExtraInfoArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
}

impl LegendaryExtraInfoArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_extra_info:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_extra_info:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryGameInfoArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "forceReload")]
    #[serde(default)]
    pub(crate) force_reload: Option<bool>,
}

impl LegendaryGameInfoArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_game_info:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_game_info:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryLaunchOptionsArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
}

impl LegendaryLaunchOptionsArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_launch_options:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_launch_options:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogChangeInstallPathArgs {
    pub(crate) app_name: String,
    pub(crate) new_app_path: String,
}

impl GogChangeInstallPathArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_change_install_path:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_change_install_path:bad-args".to_string())?;
        let new_app_path = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "gog_change_install_path:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_change_install_path:bad-args".to_string())?;
        Ok(Self {
            app_name,
            new_app_path,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileChangeInstallPathArgs {
    pub(crate) app_name: String,
    pub(crate) new_app_path: String,
}

impl NileChangeInstallPathArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_change_install_path:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_change_install_path:bad-args".to_string())?;
        let new_app_path = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "nile_change_install_path:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_change_install_path:bad-args".to_string())?;
        Ok(Self {
            app_name,
            new_app_path,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileChangeVersionPinnedStatusArgs {
    pub(crate) app_name: String,
    pub(crate) status: bool,
}

impl NileChangeVersionPinnedStatusArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_change_version_pinned_status:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_change_version_pinned_status:bad-args".to_string())?;
        let status = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "nile_change_version_pinned_status:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_change_version_pinned_status:bad-args".to_string())?;
        Ok(Self { app_name, status })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct TraySetIconArgs {
    pub(crate) variant: TraySetIconArgsVariant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum TraySetIconArgsVariant {
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "light")]
    Light,
    #[serde(rename = "dark")]
    Dark,
}

impl TraySetIconArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "tray_set_icon:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "tray_set_icon:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SettingsSetArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) key: SettingsSetArgsKey,
    #[serde(default)]
    pub(crate) value: Option<Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum SettingsSetArgsKey {
    #[serde(rename = "autoInstallDxvk")]
    AutoInstallDxvk,
    #[serde(rename = "autoInstallVkd3d")]
    AutoInstallVkd3d,
    #[serde(rename = "autoInstallDxvkNvapi")]
    AutoInstallDxvkNvapi,
    #[serde(rename = "autoSyncSaves")]
    AutoSyncSaves,
    #[serde(rename = "battlEyeRuntime")]
    BattlEyeRuntime,
    #[serde(rename = "DXVKFpsCap")]
    DXVKFpsCap,
    #[serde(rename = "eacRuntime")]
    EacRuntime,
    #[serde(rename = "enableDXVKFpsLimit")]
    EnableDXVKFpsLimit,
    #[serde(rename = "enableEsync")]
    EnableEsync,
    #[serde(rename = "enableFSR")]
    EnableFSR,
    #[serde(rename = "enableMsync")]
    EnableMsync,
    #[serde(rename = "enableFsync")]
    EnableFsync,
    #[serde(rename = "enableWineWayland")]
    EnableWineWayland,
    #[serde(rename = "enableHDR")]
    EnableHDR,
    #[serde(rename = "enableWoW64")]
    EnableWoW64,
    #[serde(rename = "gamescope")]
    Gamescope,
    #[serde(rename = "enviromentOptions")]
    EnviromentOptions,
    #[serde(rename = "ignoreGameUpdates")]
    IgnoreGameUpdates,
    #[serde(rename = "language")]
    Language,
    #[serde(rename = "launcherArgs")]
    LauncherArgs,
    #[serde(rename = "lastUsedLaunchOption")]
    LastUsedLaunchOption,
    #[serde(rename = "maxSharpness")]
    MaxSharpness,
    #[serde(rename = "nvidiaPrime")]
    NvidiaPrime,
    #[serde(rename = "offlineMode")]
    OfflineMode,
    #[serde(rename = "otherOptions")]
    OtherOptions,
    #[serde(rename = "preferSystemLibs")]
    PreferSystemLibs,
    #[serde(rename = "showFps")]
    ShowFps,
    #[serde(rename = "showMangohud")]
    ShowMangohud,
    #[serde(rename = "targetExe")]
    TargetExe,
    #[serde(rename = "useGameMode")]
    UseGameMode,
    #[serde(rename = "wineCrossoverBottle")]
    WineCrossoverBottle,
    #[serde(rename = "steamEngineOverride")]
    SteamEngineOverride,
    #[serde(rename = "engineOverride")]
    EngineOverride,
    #[serde(rename = "steamOverlayOverride")]
    SteamOverlayOverride,
    #[serde(rename = "launchWithoutSteam")]
    LaunchWithoutSteam,
    #[serde(rename = "winePrefix")]
    WinePrefix,
    #[serde(rename = "wineVersion")]
    WineVersion,
    #[serde(rename = "wrapperOptions")]
    WrapperOptions,
    #[serde(rename = "savesPath")]
    SavesPath,
    #[serde(rename = "gogSaves")]
    GogSaves,
    #[serde(rename = "beforeLaunchScriptPath")]
    BeforeLaunchScriptPath,
    #[serde(rename = "afterLaunchScriptPath")]
    AfterLaunchScriptPath,
    #[serde(rename = "verboseLogs")]
    VerboseLogs,
    #[serde(rename = "advertiseAvxForRosetta")]
    AdvertiseAvxForRosetta,
    #[serde(rename = "enableQuickSavesMenu")]
    EnableQuickSavesMenu,
    #[serde(rename = "notifyHumbleExpirations")]
    NotifyHumbleExpirations,
    #[serde(rename = "shareDetectedFixes")]
    ShareDetectedFixes,
    #[serde(rename = "addDesktopShortcuts")]
    AddDesktopShortcuts,
    #[serde(rename = "addStartMenuShortcuts")]
    AddStartMenuShortcuts,
    #[serde(rename = "addSteamShortcuts")]
    AddSteamShortcuts,
    #[serde(rename = "altGogdlBin")]
    AltGogdlBin,
    #[serde(rename = "altCometBin")]
    AltCometBin,
    #[serde(rename = "altLegendaryBin")]
    AltLegendaryBin,
    #[serde(rename = "altNileBin")]
    AltNileBin,
    #[serde(rename = "autoUpdateGames")]
    AutoUpdateGames,
    #[serde(rename = "checkForUpdatesOnStartup")]
    CheckForUpdatesOnStartup,
    #[serde(rename = "checkUpdatesInterval")]
    CheckUpdatesInterval,
    #[serde(rename = "customWinePaths")]
    CustomWinePaths,
    #[serde(rename = "trayIconVariant")]
    TrayIconVariant,
    #[serde(rename = "defaultInstallPath")]
    DefaultInstallPath,
    #[serde(rename = "defaultSteamPath")]
    DefaultSteamPath,
    #[serde(rename = "loginBackgroundPath")]
    LoginBackgroundPath,
    #[serde(rename = "sharedWinePrefix")]
    SharedWinePrefix,
    #[serde(rename = "defaultWinePrefix")]
    DefaultWinePrefix,
    #[serde(rename = "defaultWinePrefixDir")]
    DefaultWinePrefixDir,
    #[serde(rename = "disableController")]
    DisableController,
    #[serde(rename = "disablePlaytimeSync")]
    DisablePlaytimeSync,
    #[serde(rename = "disableLogs")]
    DisableLogs,
    #[serde(rename = "disableAnimations")]
    DisableAnimations,
    #[serde(rename = "disableGOGPresence")]
    DisableGOGPresence,
    #[serde(rename = "downloadNoHttps")]
    DownloadNoHttps,
    #[serde(rename = "downloadProtonToSteam")]
    DownloadProtonToSteam,
    #[serde(rename = "enableSteamNativeInstall")]
    EnableSteamNativeInstall,
    #[serde(rename = "enableSteamNativeDelete")]
    EnableSteamNativeDelete,
    #[serde(rename = "steamExperimentalInstallApp")]
    SteamExperimentalInstallApp,
    #[serde(rename = "egsLinkedPath")]
    EgsLinkedPath,
    #[serde(rename = "enableUpdates")]
    EnableUpdates,
    #[serde(rename = "exitToTray")]
    ExitToTray,
    #[serde(rename = "gamepadRepeatDelay")]
    GamepadRepeatDelay,
    #[serde(rename = "gamepadInitialRepeatDelay")]
    GamepadInitialRepeatDelay,
    #[serde(rename = "noTrayIcon")]
    NoTrayIcon,
    #[serde(rename = "experimentalFeatures")]
    ExperimentalFeatures,
    #[serde(rename = "framelessWindow")]
    FramelessWindow,
    #[serde(rename = "focusRow")]
    FocusRow,
    #[serde(rename = "dismissedSignInNotices")]
    DismissedSignInNotices,
    #[serde(rename = "hideChangelogsOnStartup")]
    HideChangelogsOnStartup,
    #[serde(rename = "hideWindowOnProtocolLaunch")]
    HideWindowOnProtocolLaunch,
    #[serde(rename = "maxWorkers")]
    MaxWorkers,
    #[serde(rename = "minimizeOnLaunch")]
    MinimizeOnLaunch,
    #[serde(rename = "startInConsoleMode")]
    StartInConsoleMode,
    #[serde(rename = "startInTray")]
    StartInTray,
    #[serde(rename = "allowInstallationBrokenAnticheat")]
    AllowInstallationBrokenAnticheat,
    #[serde(rename = "showValveProton")]
    ShowValveProton,
    #[serde(rename = "steamGridDbApiKey")]
    SteamGridDbApiKey,
}

impl SettingsSetArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "settings_set:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "settings_set:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoCrossoverRatingMapArgs {
    pub(crate) games: Vec<InfoCrossoverRatingMapArgsGamesItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoCrossoverRatingMapArgsGamesItem {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) title: String,
    pub(crate) runner: String,
}

impl InfoCrossoverRatingMapArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_crossover_rating_map:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "info_crossover_rating_map:bad-args".to_string())
    }
}

// Phase 98.1 (98.1-11): `gog_achievements` and `gog_playtime_get` lost their `rustInvoke` channels; the shell still calls the ops in
// process (`runner_misc_native`), so their argument decoders moved here from the generated contract, unchanged.
#[derive(Debug, Clone)]
pub(crate) struct GogAchievementsArgs {
    pub(crate) app_name: String,
    pub(crate) lang: Option<String>,
}

impl GogAchievementsArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_achievements:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_achievements:bad-args".to_string())?;
        let lang = args
            .get(1)
            .filter(|v| !v.is_null())
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| "gog_achievements:bad-args".to_string())?;
        Ok(Self { app_name, lang })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogPlaytimeGetArgs {
    pub(crate) app_name: String,
}

impl GogPlaytimeGetArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_playtime_get:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_playtime_get:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

// 98.1-12: the DXVK and Winetricks ops, now called only by the native handlers (`wine_facts.rs`).

#[derive(Debug, Clone)]
pub(crate) struct WineDxvkInstallRemoveArgs {
    pub(crate) request: Value,
}

impl WineDxvkInstallRemoveArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let request = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_dxvk_install_remove:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_dxvk_install_remove:bad-args".to_string())?;
        Ok(Self { request })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WineWinetricksApplyArgs {
    pub(crate) request: Value,
    pub(crate) verbs: Value,
}

impl WineWinetricksApplyArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let request = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_winetricks_apply:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_winetricks_apply:bad-args".to_string())?;
        let verbs = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "wine_winetricks_apply:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_winetricks_apply:bad-args".to_string())?;
        Ok(Self { request, verbs })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WineWinetricksAvailableArgs {
    pub(crate) request: Value,
}

impl WineWinetricksAvailableArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let request = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_winetricks_available:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_winetricks_available:bad-args".to_string())?;
        Ok(Self { request })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WineWinetricksInstalledArgs {
    pub(crate) request: Value,
}

impl WineWinetricksInstalledArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let request = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_winetricks_installed:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_winetricks_installed:bad-args".to_string())?;
        Ok(Self { request })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WineRunCommandArgs {
    pub(crate) command: Value,
}

impl WineRunCommandArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let command = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_run_command:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_run_command:bad-args".to_string())?;
        Ok(Self { command })
    }
}
#[derive(Debug, Clone)]
pub(crate) struct WineRunCommandForGameArgs {
    pub(crate) request: Value,
}

impl WineRunCommandForGameArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let request = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_run_command_for_game:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_run_command_for_game:bad-args".to_string())?;
        Ok(Self { request })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WineToolCallArgs {
    pub(crate) request: Value,
}

impl WineToolCallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let request = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_tool_call:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_tool_call:bad-args".to_string())?;
        Ok(Self { request })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogCheckOfflineInstallerArgs {
    pub(crate) app_name: String,
}

impl GogCheckOfflineInstallerArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_check_offline_installer:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_check_offline_installer:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsExistArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: ShortcutsExistArgsRunner,
    #[serde(default)]
    pub(crate) title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ShortcutsExistArgsRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

impl ShortcutsExistArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "shortcuts_exist:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "shortcuts_exist:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamAddArgs {
    pub(crate) game: ShortcutsSteamAddArgsGame,
    pub(crate) settings: ShortcutsSteamAddArgsSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ShortcutsSteamAddArgsGameRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamAddArgsGame {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: ShortcutsSteamAddArgsGameRunner,
    pub(crate) title: String,
    #[serde(rename = "isDlc")]
    pub(crate) is_dlc: bool,
    #[serde(rename = "artSquare")]
    #[serde(default)]
    pub(crate) art_square: Option<String>,
    #[serde(rename = "artCover")]
    #[serde(default)]
    pub(crate) art_cover: Option<String>,
    #[serde(rename = "artLogo")]
    #[serde(default)]
    pub(crate) art_logo: Option<String>,
    #[serde(rename = "installPath")]
    #[serde(default)]
    pub(crate) install_path: Option<String>,
    #[serde(default)]
    pub(crate) executable: Option<String>,
    #[serde(rename = "canAddSteamShortcut")]
    pub(crate) can_add_steam_shortcut: bool,
    #[serde(rename = "gogExecutable")]
    #[serde(default)]
    pub(crate) gog_executable: Option<String>,
    #[serde(rename = "gogProductIcon")]
    #[serde(default)]
    pub(crate) gog_product_icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamAddArgsSettings {
    #[serde(rename = "addDesktopShortcuts")]
    pub(crate) add_desktop_shortcuts: bool,
    #[serde(rename = "addStartMenuShortcuts")]
    pub(crate) add_start_menu_shortcuts: bool,
    #[serde(rename = "addSteamShortcuts")]
    pub(crate) add_steam_shortcuts: bool,
    #[serde(rename = "defaultSteamPath")]
    #[serde(default)]
    pub(crate) default_steam_path: Option<String>,
}

impl ShortcutsSteamAddArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "shortcuts_steam_add:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "shortcuts_steam_add:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamIsAddedArgs {
    pub(crate) game: ShortcutsSteamIsAddedArgsGame,
    pub(crate) settings: ShortcutsSteamIsAddedArgsSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ShortcutsSteamIsAddedArgsGameRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamIsAddedArgsGame {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: ShortcutsSteamIsAddedArgsGameRunner,
    pub(crate) title: String,
    #[serde(rename = "isDlc")]
    pub(crate) is_dlc: bool,
    #[serde(rename = "artSquare")]
    #[serde(default)]
    pub(crate) art_square: Option<String>,
    #[serde(rename = "artCover")]
    #[serde(default)]
    pub(crate) art_cover: Option<String>,
    #[serde(rename = "artLogo")]
    #[serde(default)]
    pub(crate) art_logo: Option<String>,
    #[serde(rename = "installPath")]
    #[serde(default)]
    pub(crate) install_path: Option<String>,
    #[serde(default)]
    pub(crate) executable: Option<String>,
    #[serde(rename = "canAddSteamShortcut")]
    pub(crate) can_add_steam_shortcut: bool,
    #[serde(rename = "gogExecutable")]
    #[serde(default)]
    pub(crate) gog_executable: Option<String>,
    #[serde(rename = "gogProductIcon")]
    #[serde(default)]
    pub(crate) gog_product_icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamIsAddedArgsSettings {
    #[serde(rename = "addDesktopShortcuts")]
    pub(crate) add_desktop_shortcuts: bool,
    #[serde(rename = "addStartMenuShortcuts")]
    pub(crate) add_start_menu_shortcuts: bool,
    #[serde(rename = "addSteamShortcuts")]
    pub(crate) add_steam_shortcuts: bool,
    #[serde(rename = "defaultSteamPath")]
    #[serde(default)]
    pub(crate) default_steam_path: Option<String>,
}

impl ShortcutsSteamIsAddedArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "shortcuts_steam_is_added:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "shortcuts_steam_is_added:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LaunchCheckWineBeforeLaunchArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: LaunchCheckWineBeforeLaunchArgsRunner,
    #[serde(rename = "wineVersion")]
    pub(crate) wine_version: Value,
    #[serde(rename = "verboseLogs")]
    #[serde(default)]
    pub(crate) verbose_logs: Option<bool>,
    #[serde(rename = "disableLogs")]
    #[serde(default)]
    pub(crate) disable_logs: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LaunchCheckWineBeforeLaunchArgsRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

impl LaunchCheckWineBeforeLaunchArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "launch_check_wine_before_launch:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "launch_check_wine_before_launch:bad-args".to_string())
    }
}

// 98.2-11 (2026-12-19): the uninstall channels, retired with the TS uninstall. `uninstall_native` calls each body in process.

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryUninstallArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
}

impl LegendaryUninstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_uninstall:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_uninstall:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogUninstallArgs {
    pub(crate) app_name: String,
    pub(crate) remove: GogUninstallArgsRemove,
    pub(crate) removal: GogUninstallArgsRemoval,
}

impl GogUninstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_uninstall:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_uninstall:bad-args".to_string())?;
        let remove = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "gog_uninstall:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_uninstall:bad-args".to_string())?;
        let removal = serde_json::from_value(
            args.get(2)
                .ok_or_else(|| "gog_uninstall:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_uninstall:bad-args".to_string())?;
        Ok(Self {
            app_name,
            remove,
            removal,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogUninstallArgsRemove {
    #[serde(rename = "shouldRemovePrefix")]
    #[serde(default)]
    pub(crate) should_remove_prefix: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogUninstallArgsRemoval {
    #[serde(rename = "protectedRoots")]
    #[serde(default)]
    pub(crate) protected_roots: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct NileUninstallArgs {
    pub(crate) app_name: String,
}

impl NileUninstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_uninstall:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_uninstall:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SideloadUninstallArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "deleteFiles")]
    #[serde(default)]
    pub(crate) delete_files: Option<bool>,
    #[serde(rename = "protectedRoots")]
    #[serde(default)]
    pub(crate) protected_roots: Option<Vec<String>>,
}

impl SideloadUninstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "sideload_uninstall:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "sideload_uninstall:bad-args".to_string())
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct SteamlaunchUninstallArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
    pub(crate) facts: Value,
}

impl std::fmt::Debug for SteamlaunchUninstallArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SteamlaunchUninstallArgs")
            .field("app_id", &self.app_id)
            .field("facts", &"<redacted>")
            .finish()
    }
}

impl SteamlaunchUninstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steamlaunch_uninstall:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steamlaunch_uninstall:bad-args".to_string())
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct SteambridgeUninstallArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
    pub(crate) removal: Value,
    pub(crate) observe: SteambridgeUninstallArgsObserve,
    /// What the uninstall box showed (quick 261231-cdj). This decode runs first, so a member it lacked would be
    /// dropped before the crate's strict one.
    pub(crate) bottle: Value,
}

impl std::fmt::Debug for SteambridgeUninstallArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SteambridgeUninstallArgs")
            .field("app_id", &self.app_id)
            .field("removal", &"<redacted>")
            .field("observe", &"<redacted>")
            .field("bottle", &"<redacted>")
            .finish()
    }
}

impl SteambridgeUninstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steambridge_uninstall:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steambridge_uninstall:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteambridgeUninstallArgsObserveRoots {
    #[serde(rename = "steamRoot")]
    pub(crate) steam_root: String,
    #[serde(rename = "bottleSteamappsRoot")]
    #[serde(default)]
    pub(crate) bottle_steamapps_root: Option<String>,
    #[serde(rename = "bridgeSteamappsRoot")]
    #[serde(default)]
    pub(crate) bridge_steamapps_root: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteambridgeUninstallArgsObserve {
    pub(crate) roots: SteambridgeUninstallArgsObserveRoots,
    #[serde(rename = "bridgeAuthoritative")]
    pub(crate) bridge_authoritative: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsRemoveArgs {
    pub(crate) game: ShortcutsRemoveArgsGame,
    pub(crate) notify: bool,
}

impl ShortcutsRemoveArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "shortcuts_remove:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "shortcuts_remove:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ShortcutsRemoveArgsGameRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsRemoveArgsGame {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: ShortcutsRemoveArgsGameRunner,
    pub(crate) title: String,
    #[serde(rename = "isDlc")]
    pub(crate) is_dlc: bool,
    #[serde(rename = "artSquare")]
    #[serde(default)]
    pub(crate) art_square: Option<String>,
    #[serde(rename = "artCover")]
    #[serde(default)]
    pub(crate) art_cover: Option<String>,
    #[serde(rename = "artLogo")]
    #[serde(default)]
    pub(crate) art_logo: Option<String>,
    #[serde(rename = "installPath")]
    #[serde(default)]
    pub(crate) install_path: Option<String>,
    #[serde(default)]
    pub(crate) executable: Option<String>,
    #[serde(rename = "canAddSteamShortcut")]
    pub(crate) can_add_steam_shortcut: bool,
    #[serde(rename = "gogExecutable")]
    #[serde(default)]
    pub(crate) gog_executable: Option<String>,
    #[serde(rename = "gogProductIcon")]
    #[serde(default)]
    pub(crate) gog_product_icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamRemoveArgs {
    pub(crate) game: ShortcutsSteamRemoveArgsGame,
    pub(crate) settings: ShortcutsSteamRemoveArgsSettings,
}

impl ShortcutsSteamRemoveArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "shortcuts_steam_remove:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "shortcuts_steam_remove:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ShortcutsSteamRemoveArgsGameRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamRemoveArgsGame {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: ShortcutsSteamRemoveArgsGameRunner,
    pub(crate) title: String,
    #[serde(rename = "isDlc")]
    pub(crate) is_dlc: bool,
    #[serde(rename = "artSquare")]
    #[serde(default)]
    pub(crate) art_square: Option<String>,
    #[serde(rename = "artCover")]
    #[serde(default)]
    pub(crate) art_cover: Option<String>,
    #[serde(rename = "artLogo")]
    #[serde(default)]
    pub(crate) art_logo: Option<String>,
    #[serde(rename = "installPath")]
    #[serde(default)]
    pub(crate) install_path: Option<String>,
    #[serde(default)]
    pub(crate) executable: Option<String>,
    #[serde(rename = "canAddSteamShortcut")]
    pub(crate) can_add_steam_shortcut: bool,
    #[serde(rename = "gogExecutable")]
    #[serde(default)]
    pub(crate) gog_executable: Option<String>,
    #[serde(rename = "gogProductIcon")]
    #[serde(default)]
    pub(crate) gog_product_icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsSteamRemoveArgsSettings {
    #[serde(rename = "addDesktopShortcuts")]
    pub(crate) add_desktop_shortcuts: bool,
    #[serde(rename = "addStartMenuShortcuts")]
    pub(crate) add_start_menu_shortcuts: bool,
    #[serde(rename = "addSteamShortcuts")]
    pub(crate) add_steam_shortcuts: bool,
    #[serde(rename = "defaultSteamPath")]
    #[serde(default)]
    pub(crate) default_steam_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryImportArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "folderPath")]
    pub(crate) folder_path: String,
    pub(crate) platform: LegendaryImportArgsPlatform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LegendaryImportArgsPlatform {
    #[serde(rename = "Win32")]
    Win32,
    #[serde(rename = "Windows")]
    Windows,
    #[serde(rename = "Mac")]
    Mac,
}

impl LegendaryImportArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_import:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "legendary_import:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogImportArgs {
    pub(crate) app_name: String,
    pub(crate) folder_path: String,
}

impl GogImportArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_import:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_import:bad-args".to_string())?;
        let folder_path = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "gog_import:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_import:bad-args".to_string())?;
        Ok(Self {
            app_name,
            folder_path,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileImportArgs {
    pub(crate) app_name: String,
    pub(crate) folder_path: String,
}

impl NileImportArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_import:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_import:bad-args".to_string())?;
        let folder_path = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "nile_import:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_import:bad-args".to_string())?;
        Ok(Self {
            app_name,
            folder_path,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogExecutableArgs {
    pub(crate) app_name: String,
}

impl GogExecutableArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_executable:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_executable:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogProductApiArgs {
    pub(crate) app_name: String,
    pub(crate) expand: Vec<String>,
}

impl GogProductApiArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_product_api:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_product_api:bad-args".to_string())?;
        let expand = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "gog_product_api:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_product_api:bad-args".to_string())?;
        Ok(Self { app_name, expand })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct LaunchEpicServiceOfflineArgs {
    pub(crate) service: Option<LaunchEpicServiceOfflineArgsService>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LaunchEpicServiceOfflineArgsService {
    #[serde(rename = "Epic Games Store")]
    EpicGamesStore,
    #[serde(rename = "Fortnite")]
    Fortnite,
    #[serde(rename = "Rocket League")]
    RocketLeague,
}

impl LaunchEpicServiceOfflineArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let service = args
            .first()
            .filter(|v| !v.is_null())
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| "launch_epic_service_offline:bad-args".to_string())?;
        Ok(Self { service })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsAddArgs {
    pub(crate) game: ShortcutsAddArgsGame,
    pub(crate) settings: ShortcutsAddArgsSettings,
    #[serde(rename = "fromMenu")]
    #[serde(default)]
    pub(crate) from_menu: Option<bool>,
    pub(crate) notify: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsAddArgsGame {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: ShortcutsAddArgsGameRunner,
    pub(crate) title: String,
    #[serde(rename = "isDlc")]
    pub(crate) is_dlc: bool,
    #[serde(rename = "artSquare")]
    #[serde(default)]
    pub(crate) art_square: Option<String>,
    #[serde(rename = "artCover")]
    #[serde(default)]
    pub(crate) art_cover: Option<String>,
    #[serde(rename = "artLogo")]
    #[serde(default)]
    pub(crate) art_logo: Option<String>,
    #[serde(rename = "installPath")]
    #[serde(default)]
    pub(crate) install_path: Option<String>,
    #[serde(default)]
    pub(crate) executable: Option<String>,
    #[serde(rename = "canAddSteamShortcut")]
    pub(crate) can_add_steam_shortcut: bool,
    #[serde(rename = "gogExecutable")]
    #[serde(default)]
    pub(crate) gog_executable: Option<String>,
    #[serde(rename = "gogProductIcon")]
    #[serde(default)]
    pub(crate) gog_product_icon: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum ShortcutsAddArgsGameRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ShortcutsAddArgsSettings {
    #[serde(rename = "addDesktopShortcuts")]
    pub(crate) add_desktop_shortcuts: bool,
    #[serde(rename = "addStartMenuShortcuts")]
    pub(crate) add_start_menu_shortcuts: bool,
    #[serde(rename = "addSteamShortcuts")]
    pub(crate) add_steam_shortcuts: bool,
    #[serde(rename = "defaultSteamPath")]
    #[serde(default)]
    pub(crate) default_steam_path: Option<String>,
}

impl ShortcutsAddArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "shortcuts_add:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "shortcuts_add:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteamsvcNoteRefreshTriggerArgs {
    pub(crate) runner: Option<String>,
    pub(crate) origin: Option<String>,
}

impl SteamsvcNoteRefreshTriggerArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steamsvc_note_refresh_trigger:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steamsvc_note_refresh_trigger:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SteamsvcRefreshArgs;

impl SteamsvcRefreshArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LegendaryRefreshArgs;

impl LegendaryRefreshArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogRefreshArgs {
    #[serde(rename = "disableLogs")]
    #[serde(default)]
    pub(crate) disable_logs: Option<bool>,
}

impl GogRefreshArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
        serde_json::from_value(first).map_err(|_| "gog_refresh:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct NileRefreshArgs;

impl NileRefreshArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct SteaminstallHelperRequestArgs {
    pub(crate) kind: SteaminstallHelperRequestArgsKind,
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
    #[serde(rename = "libraryPath")]
    #[serde(default)]
    pub(crate) library_path: Option<String>,
    #[serde(default)]
    pub(crate) wait: Option<bool>,
    #[serde(rename = "addLibrary")]
    #[serde(default)]
    pub(crate) add_library: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum SteaminstallHelperRequestArgsKind {
    #[serde(rename = "install")]
    Install,
    #[serde(rename = "move")]
    Move,
}

impl std::fmt::Debug for SteaminstallHelperRequestArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SteaminstallHelperRequestArgs")
            .field("kind", &self.kind)
            .field("app_id", &self.app_id)
            .field("library_path", &"<redacted>")
            .field("wait", &self.wait)
            .field("add_library", &self.add_library)
            .finish()
    }
}

impl SteaminstallHelperRequestArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steaminstall_helper_request:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steaminstall_helper_request:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SteaminstallLibraryTargetsArgs;

impl SteaminstallLibraryTargetsArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryMoveInstallArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "newInstallPath")]
    pub(crate) new_install_path: String,
}

impl LegendaryMoveInstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_move_install:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_move_install:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogMoveInstallArgsRemoval {
    #[serde(rename = "protectedRoots")]
    #[serde(default)]
    pub(crate) protected_roots: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct GogMoveInstallArgs {
    pub(crate) app_name: String,
    pub(crate) new_install_path: String,
    pub(crate) removal: GogMoveInstallArgsRemoval,
}

impl GogMoveInstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_move_install:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_move_install:bad-args".to_string())?;
        let new_install_path = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "gog_move_install:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_move_install:bad-args".to_string())?;
        let removal = serde_json::from_value(
            args.get(2)
                .ok_or_else(|| "gog_move_install:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_move_install:bad-args".to_string())?;
        Ok(Self {
            app_name,
            new_install_path,
            removal,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct NileMoveInstallArgsInputs {
    #[serde(rename = "protectedRoots")]
    #[serde(default)]
    pub(crate) protected_roots: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct NileMoveInstallArgs {
    pub(crate) app_name: String,
    pub(crate) new_install_path: String,
    pub(crate) inputs: NileMoveInstallArgsInputs,
}

impl NileMoveInstallArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_move_install:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_move_install:bad-args".to_string())?;
        let new_install_path = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "nile_move_install:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_move_install:bad-args".to_string())?;
        let inputs = serde_json::from_value(
            args.get(2)
                .ok_or_else(|| "nile_move_install:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_move_install:bad-args".to_string())?;
        Ok(Self {
            app_name,
            new_install_path,
            inputs,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteaminstallDetectUpdatesArgs {
    #[serde(rename = "appIds")]
    #[serde(default)]
    pub(crate) app_ids: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) force: Option<bool>,
    #[serde(rename = "timeoutMs")]
    #[serde(default)]
    pub(crate) timeout_ms: Option<i64>,
}

impl SteaminstallDetectUpdatesArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steaminstall_detect_updates:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steaminstall_detect_updates:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LegendaryListUpdateableArgs;

impl LegendaryListUpdateableArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GogListUpdateableArgs;

impl GogListUpdateableArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct NileListUpdatesArgs;

impl NileListUpdatesArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoWikiCacheClearArgs {}

impl InfoWikiCacheClearArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_wiki_cache_clear:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "info_wiki_cache_clear:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LegendaryClearCacheArgsScope {
    #[serde(rename = "all")]
    All,
    #[serde(rename = "gameinfo")]
    Gameinfo,
}

#[derive(Debug, Clone)]
pub(crate) struct LegendaryClearCacheArgs {
    pub(crate) scope: LegendaryClearCacheArgsScope,
}

impl LegendaryClearCacheArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let scope = serde_json::from_value(
            args.first()
                .ok_or_else(|| "legendary_clear_cache:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "legendary_clear_cache:bad-args".to_string())?;
        Ok(Self { scope })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LegendaryCleanupArgs;

impl LegendaryCleanupArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogClearCacheArgs {
    #[serde(rename = "keepInstalled")]
    #[serde(default)]
    pub(crate) keep_installed: Option<bool>,
}

impl GogClearCacheArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "gog_clear_cache:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "gog_clear_cache:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SideloadStopArgs {
    pub(crate) app_name: String,
}

impl SideloadStopArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "sideload_stop:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "sideload_stop:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GogRepairArgs {
    pub(crate) app_name: String,
}

impl GogRepairArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_repair:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_repair:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryRepairArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
}

impl LegendaryRepairArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_repair:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "legendary_repair:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileRepairArgs {
    pub(crate) app_name: String,
}

impl NileRepairArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_repair:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_repair:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileStopArgs {
    pub(crate) app_name: String,
}

impl NileStopArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_stop:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_stop:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileStopGameArgs {
    pub(crate) app_name: String,
    pub(crate) stop_wine: bool,
}

impl NileStopGameArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_stop_game:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_stop_game:bad-args".to_string())?;
        let stop_wine = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "nile_stop_game:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_stop_game:bad-args".to_string())?;
        Ok(Self {
            app_name,
            stop_wine,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteaminstallCancelArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
}

impl SteaminstallCancelArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steaminstall_cancel:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steaminstall_cancel:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteaminstallValidateArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
}

impl SteaminstallValidateArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steaminstall_validate:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steaminstall_validate:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteambridgeBridgeBottleSettingsArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
}

impl SteambridgeBridgeBottleSettingsArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steambridge_bridge_bottle_settings:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steambridge_bridge_bottle_settings:bad-args".to_string())
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct SteambridgeRemoveAllCopiesArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) removal: Value,
    pub(crate) observe: SteambridgeRemoveAllCopiesArgsObserve,
    /// The confirmed bottle and bridge installs; the crate decodes each strictly.
    pub(crate) copies: Vec<Value>,
    #[serde(rename = "nativeFollows")]
    pub(crate) native_follows: bool,
}

impl std::fmt::Debug for SteambridgeRemoveAllCopiesArgs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SteambridgeRemoveAllCopiesArgs")
            .field("app_name", &self.app_name)
            .field("removal", &"<redacted>")
            .field("observe", &"<redacted>")
            .field("copies", &"<redacted>")
            .field("native_follows", &self.native_follows)
            .finish()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteambridgeRemoveAllCopiesArgsObserveRoots {
    #[serde(rename = "steamRoot")]
    pub(crate) steam_root: String,
    #[serde(rename = "bottleSteamappsRoot")]
    #[serde(default)]
    pub(crate) bottle_steamapps_root: Option<String>,
    #[serde(rename = "bridgeSteamappsRoot")]
    #[serde(default)]
    pub(crate) bridge_steamapps_root: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteambridgeRemoveAllCopiesArgsObserve {
    pub(crate) roots: SteambridgeRemoveAllCopiesArgsObserveRoots,
    #[serde(rename = "bridgeAuthoritative")]
    pub(crate) bridge_authoritative: bool,
}

impl SteambridgeRemoveAllCopiesArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steambridge_remove_all_copies:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "steambridge_remove_all_copies:bad-args".to_string())
    }
}

// 98.4-12 (2026-12-21): the decoders of the ops whose `rustInvoke` wire 98.4 retired and a native caller keeps in process: the quit reads
// (`quit_native`), the link launch and Play (`launch_native`, `links_native`), the boot jobs (`boot_native`), the login window
// (`humble_login`, `oauth_native`, `native_router`), the read-only stores notice (`frontend_ready_native`) and the store ops
// `signin_dispatch` and the game page call. The bodies are the generated ones, unchanged.
#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginOpenArgs {
    pub(crate) url: String,
    pub(crate) visible: bool,
    pub(crate) user_agent: String,
}

impl HumbleLoginOpenArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let url = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_open:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_open:bad-args".to_string())?;
        let visible = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "humble_login_open:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_open:bad-args".to_string())?;
        let user_agent = serde_json::from_value(
            args.get(2)
                .ok_or_else(|| "humble_login_open:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_open:bad-args".to_string())?;
        Ok(Self {
            url,
            visible,
            user_agent,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginCookiesArgs {
    pub(crate) label: String,
    pub(crate) host: String,
    pub(crate) names: Vec<String>,
}

impl HumbleLoginCookiesArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let label = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_cookies:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_cookies:bad-args".to_string())?;
        let host = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "humble_login_cookies:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_cookies:bad-args".to_string())?;
        let names = serde_json::from_value(
            args.get(2)
                .ok_or_else(|| "humble_login_cookies:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_cookies:bad-args".to_string())?;
        Ok(Self { label, host, names })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginCookiesForDomainArgs {
    pub(crate) label: String,
    pub(crate) domain: String,
    pub(crate) names: Vec<String>,
}

impl HumbleLoginCookiesForDomainArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let label = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_cookies_for_domain:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_cookies_for_domain:bad-args".to_string())?;
        let domain = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "humble_login_cookies_for_domain:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_cookies_for_domain:bad-args".to_string())?;
        let names = serde_json::from_value(
            args.get(2)
                .ok_or_else(|| "humble_login_cookies_for_domain:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_cookies_for_domain:bad-args".to_string())?;
        Ok(Self {
            label,
            domain,
            names,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginTakeEventsArgs {
    pub(crate) label: String,
}

impl HumbleLoginTakeEventsArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let label = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_take_events:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_take_events:bad-args".to_string())?;
        Ok(Self { label })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginCloseArgs {
    pub(crate) label: String,
}

impl HumbleLoginCloseArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let label = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_close:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_close:bad-args".to_string())?;
        Ok(Self { label })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginClearCookiesArgs {
    pub(crate) label: String,
    pub(crate) domain: String,
}

impl HumbleLoginClearCookiesArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let label = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_clear_cookies:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_clear_cookies:bad-args".to_string())?;
        let domain = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "humble_login_clear_cookies:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_clear_cookies:bad-args".to_string())?;
        Ok(Self { label, domain })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumbleLoginClearStorageArgs {
    pub(crate) origin_url: String,
    pub(crate) user_agent: String,
}

impl HumbleLoginClearStorageArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let origin_url = serde_json::from_value(
            args.first()
                .ok_or_else(|| "humble_login_clear_storage:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_clear_storage:bad-args".to_string())?;
        let user_agent = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "humble_login_clear_storage:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "humble_login_clear_storage:bad-args".to_string())?;
        Ok(Self {
            origin_url,
            user_agent,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteamlaunchPlayArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
}

impl SteamlaunchPlayArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steamlaunch_play:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "steamlaunch_play:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SteamlaunchEnrichArgs {
    #[serde(rename = "appId")]
    pub(crate) app_id: String,
}

impl SteamlaunchEnrichArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "steamlaunch_enrich:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "steamlaunch_enrich:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SteambridgeHelperHostingArgs;

impl SteambridgeHelperHostingArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoAnticheatStatusArgs {
    #[serde(rename = "latestFileHash")]
    #[serde(default)]
    pub(crate) latest_file_hash: Option<String>,
}

impl InfoAnticheatStatusArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_anticheat_status:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "info_anticheat_status:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct InfoAnticheatDownloadArgs {}

impl InfoAnticheatDownloadArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "info_anticheat_download:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "info_anticheat_download:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WineReleasesInfoReadyArgs {
    pub(crate) releases_info: Value,
}

impl WineReleasesInfoReadyArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let releases_info = serde_json::from_value(
            args.first()
                .ok_or_else(|| "wine_releases_info_ready:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "wine_releases_info_ready:bad-args".to_string())?;
        Ok(Self { releases_info })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LaunchTrackedKillAllArgs;

impl LaunchTrackedKillAllArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LaunchGamesRunningArgs;

impl LaunchGamesRunningArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LaunchGamesListArgs;

impl LaunchGamesListArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LaunchRunArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) runner: LaunchRunArgsRunner,
    #[serde(rename = "launchArguments")]
    #[serde(default)]
    pub(crate) launch_arguments: Option<Value>,
    #[serde(rename = "skipVersionCheck")]
    #[serde(default)]
    pub(crate) skip_version_check: Option<bool>,
    #[serde(default)]
    pub(crate) args: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LaunchRunArgsRunner {
    #[serde(rename = "gog")]
    Gog,
    #[serde(rename = "legendary")]
    Legendary,
    #[serde(rename = "nile")]
    Nile,
    #[serde(rename = "sideload")]
    Sideload,
    #[serde(rename = "steam")]
    Steam,
}

impl LaunchRunArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "launch_run:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "launch_run:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LaunchReadoptedAnnounceArgs;

impl LaunchReadoptedAnnounceArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LegendaryRefreshInstalledArgs;

impl LegendaryRefreshInstalledArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendaryGetInstallInfoArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    #[serde(rename = "installPlatform")]
    pub(crate) install_platform: LegendaryGetInstallInfoArgsInstallPlatform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LegendaryGetInstallInfoArgsInstallPlatform {
    #[serde(rename = "Win32")]
    Win32,
    #[serde(rename = "Windows")]
    Windows,
    #[serde(rename = "Mac")]
    Mac,
}

impl LegendaryGetInstallInfoArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_get_install_info:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_get_install_info:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LegendarySyncSavesArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) arg: LegendarySyncSavesArgsArg,
    pub(crate) path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum LegendarySyncSavesArgsArg {
    #[serde(rename = "--skip-upload")]
    SkipUpload,
    #[serde(rename = "--skip-download")]
    SkipDownload,
    #[serde(rename = "--force-upload")]
    ForceUpload,
    #[serde(rename = "--force-download")]
    ForceDownload,
    #[serde(rename = "--accept-path")]
    AcceptPath,
}

impl LegendarySyncSavesArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "legendary_sync_saves:bad-args".to_string())?;
        serde_json::from_value(first.clone())
            .map_err(|_| "legendary_sync_saves:bad-args".to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LegendaryIsLoggedInArgs;

impl LegendaryIsLoggedInArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogInstallInfoArgsOptions {
    #[serde(default)]
    pub(crate) branch: Option<String>,
    #[serde(default)]
    pub(crate) build: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct GogInstallInfoArgs {
    pub(crate) app_name: String,
    pub(crate) platform: Option<String>,
    pub(crate) options: Option<GogInstallInfoArgsOptions>,
}

impl GogInstallInfoArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "gog_install_info:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "gog_install_info:bad-args".to_string())?;
        let platform = args
            .get(1)
            .filter(|v| !v.is_null())
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| "gog_install_info:bad-args".to_string())?;
        let options = args
            .get(2)
            .filter(|v| !v.is_null())
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| "gog_install_info:bad-args".to_string())?;
        Ok(Self {
            app_name,
            platform,
            options,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct GogRefreshInstalledArgs;

impl GogRefreshInstalledArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogSyncSavesArgs {
    #[serde(rename = "appName")]
    pub(crate) app_name: String,
    pub(crate) arg: GogSyncSavesArgsArg,
    #[serde(default)]
    pub(crate) locations: Option<Vec<GogSyncSavesArgsLocationsItem>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) enum GogSyncSavesArgsArg {
    #[serde(rename = "--skip-upload")]
    SkipUpload,
    #[serde(rename = "--skip-download")]
    SkipDownload,
    #[serde(rename = "--force-download")]
    ForceDownload,
    #[serde(rename = "--force-upload")]
    ForceUpload,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GogSyncSavesArgsLocationsItem {
    pub(crate) name: String,
    pub(crate) location: String,
}

impl GogSyncSavesArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "gog_sync_saves:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "gog_sync_saves:bad-args".to_string())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileInstallInfoArgs {
    pub(crate) app_name: String,
}

impl NileInstallInfoArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_install_info:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_install_info:bad-args".to_string())?;
        Ok(Self { app_name })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NileInstallStateArgs {
    pub(crate) app_name: String,
    pub(crate) state: bool,
}

impl NileInstallStateArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let app_name = serde_json::from_value(
            args.first()
                .ok_or_else(|| "nile_install_state:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_install_state:bad-args".to_string())?;
        let state = serde_json::from_value(
            args.get(1)
                .ok_or_else(|| "nile_install_state:bad-args".to_string())?
                .clone(),
        )
        .map_err(|_| "nile_install_state:bad-args".to_string())?;
        Ok(Self { app_name, state })
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct NileRefreshInstalledArgs;

impl NileRefreshInstalledArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DownloadsIsRunningArgs;

impl DownloadsIsRunningArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}
