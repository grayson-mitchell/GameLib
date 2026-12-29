//! `GOGGame.uninstall` (games.ts 1247-1418) and `GOGGame.forceUninstall` (1732-1741): the guarded removal of an installed GOG
//! title.
//!
//! **The order** (the TS's): the installed record is looked up before any path is joined; the install folder and the support
//! folder are checked together by `gamelib-safety` before anything runs (a refusal leaves the store, the files and the support
//! folder as they were, so Uninstall can be clicked again); the game's own `unins000.exe` runs (elevated on Windows, in the
//! game's prefix elsewhere); the save folders that lie inside the install folder are worked out ([`super::keep_saves`]); one
//! guarded delete takes both folders, around the kept saves; and only then is the gogdl manifest unlinked, the record dropped
//! from `installed.json`, the library refreshed, the save timestamps forgotten and the renderer told.
//!
//! **Every delete goes through `gamelib-safety`** ([`MoveSpawner::check_removal`] then [`MoveSpawner::remove_tree`], the seam the
//! install mover uses: `LaunchMover` in production, a scripted one in a test). A refusal, an unknown verdict or a census that
//! could not be read (`knownInstalls: null`) changes nothing. This file deletes no tree itself and spawns no process: the
//! uninstaller runs through the setup steps' Wine port or the elevation port, and the only file it removes is the manifest,
//! and only as a file.
//!
//! **What stays in TS** (Decision 5, TS-owned state; `gog-lifecycle-post-steps-run-in-ts`): `removeShortcuts` and
//! `removeNonSteamGame`, which the 92.1 shim runs after a done uninstall.
//!
//! **No log line names a path** (`gog-uninstall-logs-name-no-path`, D-13): the five lines the TS wrote with the install folder in
//! them say `<path>`. (The elevated step's own `Running elevated` line is `elevation.rs`'s, 92-16's, and says `<path>` for the program and each folder: `gog-elevated-log-names-no-path`.)

use std::collections::BTreeMap;
use std::path::Path;

use gamelib_launch::move_install::{Known, MoveSpawner, Tri};
use gamelib_launch::runner::call_runner::{claim_abort_id, join_path};
use gamelib_log::{Level, Prefix};
use gamelib_safety::wire::{Item, Outcome, Reason, Request, Target, TargetKind};
use gamelib_store::json::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::install::log;
use super::keep_saves::{install_save_locations, plan_kept_saves, KeptSavesPlan};
use super::InstallPorts;
use crate::ctx::{GogCtx, KnownInstalls, Platform};
use crate::elevation::{gog_uninstall_step, gog_uninstaller_switches, run_elevated_steps};
use crate::library::manifest::manifest_path;
use crate::library::overlay::refresh_installed;
use crate::library::reads::game_info_or_stub;
use crate::library::{installed_edit, write_installed};
use crate::saves::sync_saves::forget_timestamps;
use crate::saves::SaveLocation;
use crate::setup::{announce_uninstall_elevation, wait_for_permission_notice, WineCommand};
use crate::stores::{store, GogStore};

/// The fixed text of an uninstall the TS would have thrown out of: a game that is not installed, a record with no folder, a
/// spawn that could not start.
pub const FAILED: &str = "gog_uninstall:failed";

/// The fixed text of an uninstall of an app whose install, update, repair, import, move or uninstall is in flight
/// (`gog-lifecycle-refuses-an-app-in-flight`).
pub const ALREADY_RUNNING: &str = "gog_uninstall:already-running";

/// What the caller knows that this crate does not (D-20: until 92.2's Rust census the facade passes it): the cross-store
/// install census, the protected roots and the titles of the games in the census, for a refusal notice that names the other
/// game. `known_installs: None` is a census that could not be read, which `gamelib-safety` answers `unknown` and so refuses.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovalInputs {
    #[serde(default)]
    pub known_installs: KnownInstalls,
    #[serde(default)]
    pub protected_roots: Vec<String>,
    /// `titleForKnownKey` per census key.
    #[serde(default)]
    pub known_titles: BTreeMap<String, String>,
}

impl RemovalInputs {
    /// A census that is read and holds nothing, and no extra root: what a test of a lone install hands.
    pub fn empty() -> RemovalInputs {
        RemovalInputs {
            known_installs: Some(Vec::new()),
            protected_roots: Vec::new(),
            known_titles: BTreeMap::new(),
        }
    }
}

/// Whether the target platform folds case in a path (Windows and macOS).
pub(crate) fn folds_case(ctx: &GogCtx) -> bool {
    ctx.platform != Platform::Linux
}

/// The protected roots of a request: the caller's list, then any of `<home>`, `Desktop`, `Documents`, `Downloads` and
/// `Applications` it lacks (`protectedRootsFor`'s home-derived floor), de-duplicated and never empty.
pub(crate) fn protected_roots(ctx: &GogCtx, given: &[String]) -> Vec<String> {
    let home = ctx.launch.engine.paths.user_home.clone();
    let floor = std::iter::once(home.to_string_lossy().into_owned()).chain(
        ["Desktop", "Documents", "Downloads", "Applications"]
            .iter()
            .map(|name| home.join(name).to_string_lossy().into_owned()),
    );
    let mut roots: Vec<String> = Vec::new();
    for root in given.iter().cloned().chain(floor) {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// The caller's census joined with the installs this crate holds (`gog:<app>` of every other GOG install), without the
/// title's own entry (its key is the request's `selfKey`). `None` (the caller could not read the census) stays `None`, which
/// the guard answers by refusing.
pub(crate) fn joined_known(
    ctx: &GogCtx,
    app: &str,
    from_caller: &KnownInstalls,
) -> Option<Vec<Known>> {
    let self_key = format!("gog:{app}");
    let mut out: Vec<Known> = from_caller
        .as_ref()?
        .iter()
        .filter(|known| known.key != self_key)
        .cloned()
        .collect();
    let own: Vec<Known> = ctx
        .library()
        .lock()
        .installed_games
        .iter()
        .filter(|(name, _)| name.as_str() != app)
        .filter_map(|(name, record)| {
            let path = record.get("install_path")?.as_str()?;
            Some(Known {
                key: format!("gog:{name}"),
                path: path.to_string(),
            })
        })
        .collect();
    for known in own {
        if !out
            .iter()
            .any(|have| have.key == known.key && have.path == known.path)
        {
            out.push(known);
        }
    }
    Some(out)
}

/// `removalRequest(installPath, plan?)`: the install folder and the support folder, checked together. With a plan that goes
/// `Around` the kept saves the install target becomes one target per entry to delete, each under the canonical install folder
/// as its trust root; the pre-check passes no plan (the whole folder is checked before the uninstaller runs).
pub fn removal_request(
    ctx: &GogCtx,
    app: &str,
    install_path: &str,
    plan: Option<&KeptSavesPlan>,
    inputs: &RemovalInputs,
    windows_paths: bool,
) -> Request {
    let support_root = ctx.paths.gog_support_path.to_string_lossy().into_owned();
    let install_targets: Vec<Target> = match plan {
        Some(KeptSavesPlan::Around { root, remove, .. }) => remove
            .iter()
            .enumerate()
            .map(|(index, path)| Target {
                id: format!("install-{index}"),
                path: path.clone(),
                kind: TargetKind::GameInstall,
                trust_root: Some(root.clone()),
                executable: None,
            })
            .collect(),
        _ => vec![Target {
            id: "install".to_string(),
            path: install_path.to_string(),
            kind: TargetKind::GameInstall,
            trust_root: None,
            executable: None,
        }],
    };
    let mut targets = install_targets;
    targets.push(Target {
        id: "support".to_string(),
        path: join_path(windows_paths, &support_root, app),
        kind: TargetKind::GameSupport,
        trust_root: Some(support_root),
        executable: None,
    });
    Request {
        targets,
        known_installs: joined_known(ctx, app, &inputs.known_installs),
        self_key: Some(format!("gog:{app}")),
        protected_roots: protected_roots(ctx, &inputs.protected_roots),
    }
}

/// Why the guard did not let a removal through: the first blocking item's reason (`bad-reply` when there is none) and, for a
/// nested install, the other game's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Blocked {
    pub reason: String,
    pub other_key: Option<String>,
}

/// The kebab-case word of a reason (the safety wire's).
fn reason_text(reason: Reason) -> String {
    serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "bad-reply".to_string())
}

fn blocked_by(items: &[Item]) -> Blocked {
    match items.iter().find(|item| item.verdict != Tri::Yes) {
        Some(item) => Blocked {
            reason: reason_text(item.reason),
            other_key: item.other_key.clone(),
        },
        None => Blocked {
            reason: "bad-reply".to_string(),
            other_key: None,
        },
    }
}

/// `checkRemoval`: `Ok` only on an overall `yes` for a reply that answers every target.
pub(crate) async fn check(safety: &dyn MoveSpawner, request: &Request) -> Result<(), Blocked> {
    let reply = safety.check_removal(request).await;
    let answers = reply.items.len() == request.targets.len()
        && request
            .targets
            .iter()
            .all(|target| reply.items.iter().any(|item| item.id == target.id));
    if !answers {
        return Err(Blocked {
            reason: "bad-reply".to_string(),
            other_key: None,
        });
    }
    if reply.overall == Tri::Yes {
        return Ok(());
    }
    Err(blocked_by(&reply.items))
}

/// `guardedRemoveTree`: check first, then delete only on an overall `yes`. An `Err` is a refusal, or a delete whose effect is
/// not confirmed clean: the caller reports both as `failed` (the uninstaller may already have removed files).
pub(crate) async fn guarded_remove(
    safety: &dyn MoveSpawner,
    request: &Request,
) -> Result<(), Blocked> {
    check(safety, request).await?;
    let removed = safety.remove_tree(request).await;
    if removed.outcome == Outcome::Removed {
        return Ok(());
    }
    Err(blocked_by(&removed.items))
}

/// `pushRemovalRefusal`: one log line naming the op and the check that refused (no path, no title) and the closed-set
/// `removalRefusedNotice`, which names the game by title and never carries a path or an error text.
pub(crate) fn push_refusal(
    ctx: &GogCtx,
    app: &str,
    outcome: &str,
    blocked: &Blocked,
    inputs: &RemovalInputs,
) {
    ctx.launch.log_sink.general(
        Prefix::Backend,
        Level::Warning,
        &format!("[safety] uninstall {outcome}: {}", blocked.reason),
    );
    let mut payload = serde_json::Map::new();
    payload.insert("kind".into(), json!("uninstall"));
    payload.insert("outcome".into(), json!(outcome));
    payload.insert("reason".into(), json!(blocked.reason));
    payload.insert("title".into(), json!(title_of(ctx, app)));
    payload.insert("appName".into(), json!(app));
    payload.insert("runner".into(), json!("gog"));
    let other_title = blocked
        .other_key
        .as_ref()
        .and_then(|key| inputs.known_titles.get(key))
        .filter(|title| !title.is_empty());
    if let Some(other_title) = other_title {
        payload.insert("otherTitle".into(), json!(other_title));
    }
    ctx.emitter()
        .emit("removalRefusedNotice", vec![Value::Object(payload)]);
}

/// `resolveGameTitle`: the library title, else the app name.
pub(crate) fn title_of(ctx: &GogCtx, app: &str) -> String {
    match game_info_or_stub(ctx, app).get("title") {
        Some(Json::Str(title)) if !title.is_empty() => title.clone(),
        _ => app.to_string(),
    }
}

/// The installed list of `installed.json`.
pub(crate) fn installed_list(ctx: &GogCtx) -> Vec<Json> {
    match store(ctx, GogStore::Installed)
        .ok()
        .and_then(|store| store.get("installed"))
    {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    }
}

/// Takes `app` out of `installed.json` as it stands now: the removal before this may have taken minutes, and another game may
/// have been installed or removed meanwhile.
fn drop_record(ctx: &GogCtx, app: &str) {
    let _edit = installed_edit();
    let remaining: Vec<Json> = installed_list(ctx)
        .into_iter()
        .filter(|record| !is_app(record, app))
        .collect();
    write_installed(ctx, remaining);
}

pub(crate) fn is_app(record: &Json, app: &str) -> bool {
    record.get("appName").and_then(Json::as_str) == Some(app)
}

/// `{ stdout: '', stderr: '' }` with a flag: the answer of a removal that stopped short.
fn stopped(reason: &str, flag: &str) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("stdout".into(), json!(""));
    out.insert("stderr".into(), json!(reason));
    out.insert(flag.into(), json!(true));
    Value::Object(out)
}

/// The `gogSaves` of the game's settings and the library entry's cached save templates resolved under the install folder: the
/// save folders an uninstall keeps.
fn kept_save_locations(
    ctx: &GogCtx,
    app: &str,
    settings: &Value,
    install_path: &str,
) -> Vec<SaveLocation> {
    let from_settings = |value: &Value| -> Vec<SaveLocation> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| SaveLocation {
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                location: item
                    .get("location")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
            .collect()
    };
    let mut locations = settings
        .get("gogSaves")
        .map(from_settings)
        .unwrap_or_default();
    let templates = game_info_or_stub(ctx, app)
        .get("gog_save_location")
        .map(Json::to_value)
        .map(|value| from_settings(&value))
        .unwrap_or_default();
    locations.extend(install_save_locations(install_path, &templates));
    locations
}

/// `GOGGame.uninstall`. `Err` is where the TS rejected (a fixed text): a game that is not installed, a record with no folder, an
/// elevated launch that could not start, or the shutdown that ended the wait for the permission notice. A refusal or a failed
/// delete is not an error: it is the answer (`{stdout, stderr: <reason>, refused | failed: true}`) with the notice sent.
pub async fn uninstall(
    ctx: &GogCtx,
    app: &str,
    should_remove_prefix: bool,
    inputs: &RemovalInputs,
    safety: &dyn MoveSpawner,
    ports: &InstallPorts,
) -> Result<Value, String> {
    // One op per app: the claim is taken before anything is read and held to the end, so a second uninstall, an install or an update
    // of the app answers the fixed text instead of racing the first (`gog-lifecycle-refuses-an-app-in-flight`).
    let claim = claim_abort_id(&ctx.launch, app).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    claim
        .scope(uninstall_claimed(
            ctx,
            app,
            should_remove_prefix,
            inputs,
            safety,
            ports,
        ))
        .await
}

/// The body of `uninstall` that runs holding the app's abort claim.
async fn uninstall_claimed(
    ctx: &GogCtx,
    app: &str,
    should_remove_prefix: bool,
    inputs: &RemovalInputs,
    safety: &dyn MoveSpawner,
    ports: &InstallPorts,
) -> Result<Value, String> {
    // The record first: nothing is joined to a path before the app is known to be installed.
    let installed = installed_list(ctx);
    let record = installed
        .iter()
        .find(|record| is_app(record, app))
        .ok_or_else(|| FAILED.to_string())?;
    let install_path = match record.get("install_path") {
        Some(Json::Str(path)) if !path.is_empty() => path.clone(),
        _ => return Err(FAILED.to_string()),
    };
    let windows_paths = ports.windows_paths;

    // D-10: check BEFORE the installed list is touched and before the uninstaller runs.
    let pre = removal_request(ctx, app, &install_path, None, inputs, windows_paths);
    if let Err(blocked) = check(safety, &pre).await {
        push_refusal(ctx, app, "refused", &blocked, inputs);
        return Ok(stopped(&blocked.reason, "refused"));
    }

    log(ctx, Level::Info, "Removing <path>");
    // Also supplies the stored save folders that uninstall keeps (261127-v8b).
    let settings = ports.steps.game_settings(app);
    let uninstaller = join_path(windows_paths, &install_path, "unins000.exe");
    if Path::new(&uninstaller).exists() {
        run_uninstaller(
            ctx,
            app,
            &install_path,
            &uninstaller,
            &settings,
            should_remove_prefix,
            ports,
        )
        .await?;
    }

    // 261127-v8b: `unins000.exe /KEEPSAVES` keeps saves, and the delete below must not undo that for a save folder inside the
    // install folder.
    let locations = kept_save_locations(ctx, app, &settings, &install_path);
    let insensitive = folds_case(ctx);
    let plan = {
        let path = install_path.clone();
        tokio::task::spawn_blocking(move || plan_kept_saves(&path, &locations, insensitive))
            .await
            .map_err(|_| FAILED.to_string())?
    };
    match &plan {
        KeptSavesPlan::Unreadable => {
            log(
                ctx,
                Level::Warning,
                "Could not list a folder on the way to a save folder, so nothing more was deleted from <path>",
            );
            let blocked = Blocked {
                reason: "canonicalize-failed".to_string(),
                other_key: None,
            };
            push_refusal(ctx, app, "failed", &blocked, inputs);
            return Ok(stopped(&blocked.reason, "failed"));
        }
        KeptSavesPlan::WholeTree { root_save: true } => {
            log(
                ctx,
                Level::Warning,
                "A save location is the install folder itself and cannot be kept apart from the game files: <path>",
            );
        }
        _ => {}
    }

    // One guarded delete over both folders. The uninstaller may already have removed files, so a non-removed outcome is
    // reported as failed, never as "nothing was deleted".
    let request = removal_request(ctx, app, &install_path, Some(&plan), inputs, windows_paths);
    if let Err(blocked) = guarded_remove(safety, &request).await {
        push_refusal(ctx, app, "failed", &blocked, inputs);
        return Ok(stopped(&blocked.reason, "failed"));
    }
    if let KeptSavesPlan::Around { kept, .. } = &plan {
        log(
            ctx,
            Level::Info,
            &format!(
                "Kept {} save folder(s) inside the install folder",
                kept.len()
            ),
        );
    }

    // The manifest is unlinked as a file only, so gogdl does not try to patch the not installed game.
    if let Some(manifest) = manifest_path(ctx, app) {
        if std::fs::symlink_metadata(&manifest).is_ok_and(|meta| !meta.is_dir()) {
            let _ = std::fs::remove_file(&manifest);
        }
    }
    drop_record(ctx, app);
    refresh_installed(ctx);
    let mut game = game_info_or_stub(ctx, app).to_value();
    game["is_installed"] = json!(false);
    game["install"] = json!({ "is_dlc": false });
    forget_timestamps(ctx, app);
    ctx.emitter().emit("pushGameToLibrary", vec![game]);
    Ok(json!({ "stdout": "", "stderr": "" }))
}

/// Runs `unins000.exe /VERYSILENT /ProductId=<app> /galaxyclient /KEEPSAVES`: elevated on a Windows host (behind the notice
/// that names the game and its lead), in the game's own prefix elsewhere (not when the prefix goes too, or is gone).
async fn run_uninstaller(
    ctx: &GogCtx,
    app: &str,
    install_path: &str,
    uninstaller: &str,
    settings: &Value,
    should_remove_prefix: bool,
    ports: &InstallPorts,
) -> Result<(), String> {
    let windows_host = ctx.platform == Platform::Windows;
    // Off Windows the Wine path of the install folder is asked for as the TS asked; it is only the Windows run's `/dir`, so
    // a failed answer ends nothing here.
    let install_directory = if windows_host {
        install_path.to_string()
    } else {
        ports
            .steps
            .wine_path_win(install_path, settings)
            .await
            .unwrap_or_else(|_| install_path.to_string())
    };
    let switches = gog_uninstaller_switches(app);
    let mut command = vec![uninstaller.to_string()];
    command.extend(switches.iter().cloned());
    // The line shows what is run with every folder as `<path>`: the uninstaller, and on Windows the `/dir` it is pointed at.
    let mut shown = vec!["<path>".to_string()];
    shown.extend(switches);
    if windows_host {
        shown.push("/dir=<path>".to_string());
    }
    log(
        ctx,
        Level::Info,
        &format!("Executing uninstall command {}", shown.join(" ")),
    );

    if !windows_host {
        let prefix_exists = settings
            .get("winePrefix")
            .and_then(Value::as_str)
            .is_some_and(|prefix| !prefix.is_empty() && Path::new(prefix).exists());
        if prefix_exists && !should_remove_prefix {
            let _ = ports
                .steps
                .run_wine_command(WineCommand {
                    command_parts: command,
                    game_settings: settings.clone(),
                    wait: true,
                    proton_verb: "run".to_string(),
                    game_install_path: None,
                    skip_prefix_check: false,
                    start_folder: None,
                })
                .await;
        }
        return Ok(());
    }
    // Elevation stays (quick 261120-uzn): launched without it the uninstaller would self-elevate (the same single prompt) or
    // run unelevated and leave the machine-wide registry entries the elevated setup step wrote orphaned while the files are
    // deleted anyway. A notice naming the game goes out first and gets the setup notice's lead (261205-bgm).
    let title = title_of(ctx, app);
    if announce_uninstall_elevation(ctx, &title) && !wait_for_permission_notice(ctx).await {
        return Err(FAILED.to_string());
    }
    let step = gog_uninstall_step(uninstaller, app, &install_directory);
    run_elevated_steps(ctx, &*ports.elevated, &[step])
        .await
        .map_err(|_| FAILED.to_string())?;
    Ok(())
}

/// `GOGGame.forceUninstall`: the entry leaves `installed.json` and nothing is deleted from disk. The library refreshes and the
/// renderer is told (the game as the library now holds it). `Err` is a store that cannot be written.
pub async fn force_uninstall(ctx: &GogCtx, app: &str) -> Result<(), String> {
    drop_record(ctx, app);
    refresh_installed(ctx);
    let game = game_info_or_stub(ctx, app).to_value();
    ctx.emitter().emit("pushGameToLibrary", vec![game]);
    Ok(())
}
