//! The `saves` op slice: the GOG cloud save ops (owned by 92-22). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! - `gog_default_save_paths` (`getDefaultGogSavePaths`, [`save_path`]): `[{appName, alreadyDefined, documents}, RunnerHost]`
//!   answers the resolved locations `[{name, location}]`. `documents` is a caller fact (Decision 3): the shell reads the
//!   Documents folder (the registry on Windows, the known folder elsewhere) because this crate reads no environment, and
//!   passes `null` when it could not.
//! - `gog_sync_saves` (`GOGGame.syncSaves`, [`sync_saves`]): `[{appName, arg, locations}, RunnerHost]` answers the text gogdl
//!   printed, or one of the three fixed answers. `locations` may be `null` (the TS `undefined`). `arg` is one of the four
//!   [`sync_saves::SYNC_FLAGS`] and is checked before anything runs.
//!
//! A bad argument is the fixed `<op>:bad-args`, which never echoes what was sent; the limits are the renderer channel's
//! (`runnerMisc.ts`: a name up to 4096 characters, a path up to 4096 with no NUL, up to 1024 locations).

pub mod save_path;
pub mod sync_saves;

use std::sync::Arc;

use gamelib_launch::runner::call_runner::RunnerHost;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ctx::{GogCtx, Platform};
use crate::library::reads::is_plain_app_name;
use crate::{decode, OpSlice, RouteFuture};

use save_path::{LaunchSaveWine, SaveWine};

pub const SLICE: OpSlice = OpSlice {
    module: "saves",
    ops: &["gog_default_save_paths", "gog_sync_saves"],
    cli_only_ops: &[],
    runner_host_ops: &["gog_default_save_paths", "gog_sync_saves"],
    route,
};

/// One save location: its name and the folder (`GOGCloudSavesLocation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveLocation {
    pub name: String,
    pub location: String,
}

/// The host's path style: whether `%VAR%` (and not `$VAR`) expands, and whether a path is normalized as `path.win32` does.
/// The two differ only in a replay: the oracle ran a Windows platform with POSIX paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathFlavor {
    pub windows: bool,
    pub windows_paths: bool,
}

impl PathFlavor {
    /// The flavor of the host the context was built for.
    pub fn of(ctx: &GogCtx) -> PathFlavor {
        let windows = ctx.platform == Platform::Windows;
        PathFlavor {
            windows,
            windows_paths: windows,
        }
    }
}

/// What the save-path resolution asks of the machine around it, one port each, so a test scripts them: `winepath` for a title
/// that is not native, the Documents folder the caller read, and the host's path style.
#[derive(Clone)]
pub struct SavePorts {
    pub wine: Arc<dyn SaveWine>,
    /// The Documents folder: `None` when the caller could not read it (the locations that need it are left out).
    pub documents: Option<String>,
    pub flavor: PathFlavor,
}

impl SavePorts {
    /// The ports `gog_default_save_paths` runs with: the launch crate's `winepath` and the host's own path style.
    pub fn production(ctx: &GogCtx, documents: Option<String>) -> SavePorts {
        SavePorts {
            wine: Arc::new(LaunchSaveWine::new(ctx.launch.clone())),
            documents,
            flavor: PathFlavor::of(ctx),
        }
    }
}

/// `gog_default_save_paths`' first argument.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PathsArgs {
    pub app_name: String,
    #[serde(default)]
    pub already_defined: Vec<SaveLocation>,
    #[serde(default)]
    pub documents: Option<String>,
}

/// `gog_sync_saves`' first argument.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyncArgs {
    pub app_name: String,
    pub arg: String,
    #[serde(default)]
    pub locations: Option<Vec<SaveLocation>>,
}

/// `z.string().max(4096)` counts UTF-16 units.
fn within_limit(text: &str) -> bool {
    gamelib_engine::jsutil::utf16_len(text) <= 4096
}

fn valid_locations(list: &[SaveLocation]) -> bool {
    list.len() <= 1024
        && list.iter().all(|l| {
            within_limit(&l.name) && within_limit(&l.location) && !l.location.contains('\0')
        })
}

/// `[{appName, alreadyDefined?, documents?}, RunnerHost]`, strictly.
pub fn decode_paths(op: &str, args: &[Value]) -> Result<(PathsArgs, RunnerHost), String> {
    let (paths, host) = decode::<(PathsArgs, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&paths.app_name)
        || !valid_locations(&paths.already_defined)
        || paths
            .documents
            .as_deref()
            .is_some_and(|d| !within_limit(d) || d.contains('\0'))
    {
        return Err(format!("{op}:bad-args"));
    }
    Ok((paths, host))
}

/// `[{appName, arg, locations?}, RunnerHost]`, strictly.
pub fn decode_sync(op: &str, args: &[Value]) -> Result<(SyncArgs, RunnerHost), String> {
    let (sync, host) = decode::<(SyncArgs, RunnerHost)>(op, args)?;
    if !is_plain_app_name(&sync.app_name)
        || !sync_saves::is_sync_flag(&sync.arg)
        || !sync.locations.as_deref().map_or(true, valid_locations)
    {
        return Err(format!("{op}:bad-args"));
    }
    Ok((sync, host))
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `getDefaultGogSavePaths`. Arguments `[{appName, alreadyDefined?, documents?}, RunnerHost]`. Answers
            // `[{name, location}]`.
            "gog_default_save_paths" => {
                let (paths, host): (PathsArgs, RunnerHost) = decode_paths(op, args)?;
                let ports = SavePorts::production(ctx, paths.documents.clone());
                let locations = save_path::default_gog_save_paths(
                    ctx,
                    &host,
                    &paths.app_name,
                    &paths.already_defined,
                    &ports,
                )
                .await?;
                Ok(Value::Array(
                    locations
                        .iter()
                        .map(|l| json!({ "name": l.name, "location": l.location }))
                        .collect(),
                ))
            }
            // `GOGGame.syncSaves`. Arguments `[{appName, arg, locations?}, RunnerHost]`. Answers the text gogdl printed.
            "gog_sync_saves" => {
                let (sync, host): (SyncArgs, RunnerHost) = decode_sync(op, args)?;
                sync_saves::sync_saves(
                    ctx,
                    &host,
                    &sync.app_name,
                    &sync.arg,
                    sync.locations.as_deref(),
                )
                .await
                .map(Value::String)
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
