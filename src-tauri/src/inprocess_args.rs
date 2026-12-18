//! Argument decoders for the in-process ops that kept a Rust caller after their `rustInvoke` channel was retired (98-13).
//!
//! Each struct below was generated into `ipc_contract.rs` from the channel's strict zod tuple while the sidecar could still
//! send the channel. The sidecar no longer can (the constant, schema and shell arm are gone, so a compromised sidecar cannot
//! reach the op), but the native handlers (`store_embed_native`, `game_native`, `app_shell_native`, `connectivity_native`,
//! `native_router`, the runner dispatchers' decode tables, the sideload recents seam and, for `tray_set_icon` since 98.1-09,
//! `tray`) still call the same ops in process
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
