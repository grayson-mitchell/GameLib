//! The Galaxy Common Redistributables pieces (92-16, D-13): the port of `gog/redist.ts` and the redist half of
//! `gog/setup.ts`. The check that decides whether an update is due (`checkForRedistUpdates`) and its HTTP request
//! are 92-20's; it builds on the readers here, so there is one manifest reader.
//!
//! - [`read_redist_manifest`]: `<tools>/redist/gog/.gogdl-redist-manifest` (`HGLInstalled`, `build_id`,
//!   `depots[].{dependencyId, readableName, executable{path, arguments}}`), through the JS `JSON.parse` of 92-13.
//! - [`required_redist_list`] (`getRequiredRedistList`): `ISI` first, then the dependencies every installed game's
//!   gogdl manifest names, de-duplicated in order. **Delta `gog-required-redist-sorted-scan`:** the TS read the folder
//!   in `readdir` order, which the OS decides and no recording can pin across three systems; the scan here is sorted by
//!   name, so the list is the same everywhere.
//! - [`update_redist`] (`updateRedist`): `gogdl redist --ids <ids> --path <redist folder> [--max-workers <n>]`, under
//!   abort id `gog-redist`, log prefix `GOG REDIST:`, the `gogRedist` log target and the observer the caller hands in
//!   (the install progress sink, 92-21).
//! - [`queue_element`] (`createRedistDMQueueElement`): the download queue element of the redist update.
//!
//! What this module never logs: a manifest's text, a parse error's position, the stderr of a failed run. A manifest
//! that is not JSON is logged by its name and its length only.

use std::sync::Arc;

use gamelib_engine::config::global_settings_merged;
use gamelib_engine::jsutil::js_truthy;
use gamelib_knownfix::jsvalue::JsValue;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_log::frame::FrameTarget;
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};

use crate::command::{GogdlCommand, RedistArgs};
use crate::ctx::GogCtx;
use crate::parse::output::{json_parse, property};
use crate::runner::{run_gogdl, RunOptions};

/// The id the redist run is ended by, and the app name the queue carries.
pub const GOG_REDIST: &str = "gog-redist";

/// The folder's manifest file name.
pub const REDIST_MANIFEST_NAME: &str = ".gogdl-redist-manifest";

/// What a failed read of the manifests folder is (the TS let the `readFile` rejection propagate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedistError {
    /// A gogdl manifest could not be read.
    Read,
}

impl std::fmt::Display for RedistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("redist-read-failed")
    }
}

impl std::error::Error for RedistError {}

/// One redistributable's installer: the path under the redist folder and its argument text (`shlex` words).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedistExecutable {
    pub path: String,
    pub arguments: String,
}

/// One entry of the manifest's `depots`. A field of the wrong type is absent: the TS read it by name and a wrong
/// type would have thrown where it was used, which the callers report as a malformed manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedistDepot {
    pub dependency_id: Option<String>,
    pub readable_name: Option<String>,
    pub executable: Option<RedistExecutable>,
    /// `executable.path` on its own, which says where the depot is installed whether or not it has arguments.
    pub installer_path: Option<String>,
}

/// The redist manifest as the setup and the update check read it.
#[derive(Debug, Clone, PartialEq)]
pub struct RedistManifest {
    /// `HGLInstalled`: the redistributables installed into the redist folder (the strings of the array).
    pub hgl_installed: Option<Vec<String>>,
    /// `build_id`, as the manifest wrote it.
    pub build_id: Option<JsValue>,
    pub depots: Vec<RedistDepot>,
}

/// What reading the manifest found.
#[derive(Debug, Clone, PartialEq)]
pub enum RedistManifestRead {
    /// No file (`existsSync` was false).
    Missing,
    /// The file exists and could not be read.
    Unreadable,
    /// The text is not JSON; only its length in UTF-16 units is kept (the TS logged V8's excerpt of it).
    Unparseable {
        utf16_len: usize,
    },
    /// JSON, but with no `depots` array: the TS threw where it first used it.
    Malformed,
    Parsed(RedistManifest),
}

fn string_of(value: Option<&JsValue>) -> Option<String> {
    match value {
        Some(JsValue::String(text)) => Some(text.clone()),
        _ => None,
    }
}

fn depot_of(value: &JsValue) -> RedistDepot {
    let executable = property(value, "executable").and_then(|exe| {
        Some(RedistExecutable {
            path: string_of(property(exe, "path"))?,
            arguments: string_of(property(exe, "arguments"))?,
        })
    });
    RedistDepot {
        dependency_id: string_of(property(value, "dependencyId")),
        readable_name: string_of(property(value, "readableName")),
        executable,
        installer_path: string_of(
            property(value, "executable").and_then(|exe| property(exe, "path")),
        ),
    }
}

/// Reads `path` as the redist manifest.
pub fn read_redist_manifest(path: &std::path::Path) -> RedistManifestRead {
    if !path.exists() {
        return RedistManifestRead::Missing;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return RedistManifestRead::Unreadable;
    };
    // `readFile(..., 'utf8')` replaces what is not UTF-8 and never throws on it.
    let text = String::from_utf8_lossy(&bytes);
    let parsed = match json_parse(&text) {
        Ok(parsed) => parsed,
        Err(failure) => {
            return RedistManifestRead::Unparseable {
                utf16_len: failure.utf16_len,
            }
        }
    };
    let Some(JsValue::Array(depots)) = property(&parsed, "depots") else {
        return RedistManifestRead::Malformed;
    };
    let hgl_installed = match property(&parsed, "HGLInstalled") {
        Some(JsValue::Array(items)) => Some(
            items
                .iter()
                .filter_map(|item| string_of(Some(item)))
                .collect(),
        ),
        _ => None,
    };
    RedistManifestRead::Parsed(RedistManifest {
        hgl_installed,
        build_id: property(&parsed, "build_id").cloned(),
        depots: depots.iter().map(depot_of).collect(),
    })
}

/// Whether what is installed in the redist folder covers `ISI` and every one of `dependencies`, by the rule of the
/// boot check: only a depot whose installer path starts with `__redist` goes into that folder and must be listed in
/// `HGLInstalled`; the others are installed into the game's own folder. What cannot be told is not covered, so the
/// redistributables are queued. A newer build id is the boot check's to find.
pub fn covers(manifest: &RedistManifest, dependencies: &[String]) -> bool {
    let Some(installed) = &manifest.hgl_installed else {
        return false;
    };
    std::iter::once("ISI")
        .chain(dependencies.iter().map(String::as_str))
        .all(|dependency| {
            let depot = manifest
                .depots
                .iter()
                .find(|depot| depot.dependency_id.as_deref() == Some(dependency));
            let Some(path) = depot.and_then(|depot| depot.installer_path.as_deref()) else {
                return false;
            };
            !path.starts_with("__redist") || installed.iter().any(|have| have == dependency)
        })
}

/// A game manifest's `version`, `=== 1`.
pub fn is_v1(manifest: &JsValue) -> bool {
    matches!(property(manifest, "version"), Some(JsValue::Number(n)) if n.as_f64() == Some(1.0))
}

/// A game manifest's `version`, `=== 2`.
pub fn is_v2(manifest: &JsValue) -> bool {
    matches!(property(manifest, "version"), Some(JsValue::Number(n)) if n.as_f64() == Some(2.0))
}

/// The `redist` keys of a v1 manifest's `product.depots`, in order (every depot that has the key as a string). `None`
/// when there is no `product.depots` array: the TS threw there.
pub fn v1_redists(manifest: &JsValue) -> Option<Vec<String>> {
    let Some(JsValue::Array(depots)) =
        property(manifest, "product").and_then(|p| property(p, "depots"))
    else {
        return None;
    };
    Some(
        depots
            .iter()
            .filter_map(|depot| string_of(property(depot, "redist")))
            .collect(),
    )
}

/// A v2 manifest's `dependencies || []` (the strings of the array).
pub fn v2_dependencies(manifest: &JsValue) -> Vec<String> {
    match property(manifest, "dependencies") {
        Some(JsValue::Array(items)) => items
            .iter()
            .filter_map(|item| string_of(Some(item)))
            .collect(),
        _ => Vec::new(),
    }
}

fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// `getRequiredRedistList`: `ISI`, then every installed game's dependencies (the manifests folder, sorted by name).
/// Without the folder the list is `["ISI"]`. A manifest that is not JSON, or has no `product.depots` where it says
/// version 1, is logged by name and skipped.
pub fn required_redist_list(ctx: &GogCtx) -> Result<Vec<String>, RedistError> {
    let dir = &ctx.paths.manifests_dir;
    let mut redist = vec!["ISI".to_string()];
    if !dir.exists() {
        return Ok(redist);
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|_| RedistError::Read)?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    for name in names {
        let bytes = std::fs::read(dir.join(&name)).map_err(|_| RedistError::Read)?;
        let text = String::from_utf8_lossy(&bytes);
        let Ok(manifest) = json_parse(&text) else {
            log(
                ctx,
                Level::Error,
                &format!("REDIST: Unable to parse manifest {name}"),
            );
            continue;
        };
        if is_v1(&manifest) {
            let Some(found) = v1_redists(&manifest) else {
                log(
                    ctx,
                    Level::Error,
                    &format!("REDIST: Unable to parse manifest {name}"),
                );
                continue;
            };
            for dependency in found {
                push_unique(&mut redist, dependency);
            }
        } else if is_v2(&manifest) {
            for dependency in v2_dependencies(&manifest) {
                push_unique(&mut redist, dependency);
            }
        }
    }
    Ok(redist)
}

/// What a redist update answers (`{status: 'done' | 'error' | 'abort'}`). `Abort` is a run the user ended: the TS answered it
/// `done` (WR-01, `gog-redist-update-abort-answers-abort`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedistStatus {
    Done,
    Error,
    Abort,
}

impl RedistStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RedistStatus::Done => "done",
            RedistStatus::Error => "error",
            RedistStatus::Abort => "abort",
        }
    }
}

/// The two writers the TS handed `runRunnerCommand`: the `gogRedist` log (never disabled) and the gog runner's,
/// which the global `disableLogs` switches off. Each rotates on its first entry.
fn redist_log_targets(disable_logs: bool) -> Vec<LogHandOff> {
    vec![
        LogHandOff {
            target: FrameTarget {
                kind: "gogRedist".to_string(),
                app_name: None,
                runner: None,
                log_type: None,
            },
            disabled: false,
            rotate: true,
        },
        LogHandOff {
            target: FrameTarget {
                kind: "runner".to_string(),
                app_name: None,
                runner: Some("gog".to_string()),
                log_type: None,
            },
            disabled: disable_logs,
            rotate: true,
        },
    ]
}

/// `updateRedist`: downloads `ids` into the redist folder through gogdl. `--max-workers` is passed only for a
/// truthy global `maxWorkers`. A failed run logs one fixed line (no stderr text) and answers `Error`.
pub async fn update_redist(
    ctx: &GogCtx,
    ids: &[String],
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> RedistStatus {
    let settings = global_settings_merged(&ctx.launch.engine, &ctx.launch.engine.settings_facts);
    let max_workers = settings
        .get("maxWorkers")
        .filter(|value| js_truthy(value))
        .and_then(Value::as_f64);
    let disable_logs = settings.get("disableLogs").is_some_and(js_truthy);
    log(ctx, Level::Info, "Updating GOG redistributables");
    let command = GogdlCommand::Redist(RedistArgs {
        ids: ids.to_vec(),
        path: ctx.paths.gog_redist_path.to_string_lossy().into_owned(),
        max_workers,
    });
    let options = RunOptions {
        abort_id: Some(GOG_REDIST.to_string()),
        log_message_prefix: Some("GOG REDIST:".to_string()),
        log_targets: redist_log_targets(disable_logs),
        observe: true,
        ..RunOptions::default()
    };
    match run_gogdl(ctx, &command, options, host, sink).await {
        // The abort is read before the error, as the game update's is (`gog-update-abort-answers-abort`): a run the user
        // ended is no failure and no finished download, so the download manager must not mark the redist done (WR-01).
        Ok(result) if result.abort == Some(true) => RedistStatus::Abort,
        Ok(result) if result.error.is_none() => RedistStatus::Done,
        Ok(result) => {
            // The runner's text is `Process exited with code N` for a failed run, and the OS's for a start failure
            // (which can name a path): only the first is kept.
            let code = result
                .error
                .as_deref()
                .filter(|text| text.starts_with("Process exited with code "));
            log(
                ctx,
                Level::Error,
                &match code {
                    Some(text) => format!("Failed to update redist {text}"),
                    None => "Failed to update redist".to_string(),
                },
            );
            RedistStatus::Error
        }
        Err(_) => {
            log(ctx, Level::Error, "Failed to update redist");
            RedistStatus::Error
        }
    }
}

/// `createRedistDMQueueElement`: the queue element of the redist update, from the library's `gog-redist` entry.
pub fn queue_element(ctx: &GogCtx, game_info: &Value) -> Value {
    json!({
        "params": {
            "appName": GOG_REDIST,
            "runner": "gog",
            "path": ctx.paths.gog_redist_path.to_string_lossy(),
            "platformToInstall": "windows",
            "gameInfo": game_info,
            "size": "?? MB",
        },
        "addToQueueTime": ctx.clock().now_ms(),
        "startTime": 0,
        "endTime": 0,
        "type": "update",
    })
}

/// `pushRedistUpdateToQueue`'s test: whether the redist update is already queued.
pub fn is_queued(queued_app_names: &[String]) -> bool {
    queued_app_names.iter().any(|name| name == GOG_REDIST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depot(dependency: &str, path: Option<&str>) -> RedistDepot {
        RedistDepot {
            dependency_id: Some(dependency.to_string()),
            readable_name: None,
            executable: None,
            installer_path: path.map(str::to_string),
        }
    }

    fn manifest(installed: Option<&[&str]>) -> RedistManifest {
        RedistManifest {
            hgl_installed: installed.map(|list| list.iter().map(|s| s.to_string()).collect()),
            build_id: None,
            depots: vec![
                depot("ISI", Some("__redist/ISI/setup.exe")),
                depot("MSVC", Some("__redist/MSVC/setup.exe")),
                depot("DX", Some("__redist/DX/setup.exe")),
                depot("LOCAL", Some("commonredist/setup.exe")),
                depot("BARE", None),
            ],
        }
    }

    fn listed(dependencies: &[&str]) -> Vec<String> {
        dependencies.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn covers_needs_isi_and_every_dependency_that_goes_into_the_folder() {
        let have = manifest(Some(&["ISI", "MSVC"]));
        assert!(covers(&have, &[]));
        assert!(covers(&have, &listed(&["MSVC"])));
        assert!(!covers(&have, &listed(&["MSVC", "DX"])));
        // Installed into the game's own folder, so the shared one needs nothing.
        assert!(covers(&have, &listed(&["LOCAL", "MSVC"])));
        assert!(!covers(&manifest(Some(&["MSVC"])), &[]));
        assert!(covers(&manifest(Some(&["ISI"])), &[]));
    }

    #[test]
    fn covers_counts_what_it_cannot_tell_as_missing() {
        let have = manifest(Some(&["ISI", "UNKNOWN", "BARE"]));
        assert!(!covers(&have, &listed(&["UNKNOWN"])));
        assert!(!covers(&have, &listed(&["BARE"])));
        assert!(!covers(&manifest(None), &[]));
    }
}
