//! `getDefaultLegendarySavePath` (`save_sync.ts` 51-129): the save path legendary computes for a title, by running
//! `legendary sync-saves <app> --skip-upload --skip-download --accept-path`.
//!
//! The steps, in the TS order (every one is pinned by a `golden/flows` `defaultsavepath` case, recorded from the TS
//! before this module existed, 91.2-07, D-13):
//!
//! 1. the entry's `save_folder` is logged; when the entry holds a `save_path`, that stored path is discarded first by
//!    rewriting `installed.json` with `save_path: null` (legendary keeps a stored path and would not compute a new one).
//!    A discard that cannot be done answers the stored path and logs it;
//! 2. a title that is not native to this host has its Wine prefix checked ([`SavePathWine::verify_prefix`]);
//! 3. the run, under the abort id `<app>-savePath` with the message prefix `Getting default save path`, with the Wine
//!    environment of the title when it is not native;
//! 4. the installed set is read again and the entry's `save_path` is the answer, an empty text (and an error line) when
//!    legendary stored none.
//!
//! The rewrite of step 1 is done under the lock legendary itself holds on `installed.json` while it installs, updates or
//! moves a title ([`discard_stored_save_path`]): with the lock taken elsewhere the file is left alone and the stored path is
//! the answer (91.2 review WR-03).
//!
//! This is the only place the sidecar's TypeScript wrote `installed.json`; the one write is now this module's, through
//! the store crate's atomic writer (`golden/flows/deltas.json`, `legendary-default-save-path-logs-no-path`: the three
//! log lines that carried the path, or the JS error, carry neither here, Prohibition 1).
//!
//! Run twice for the same title it answers the same path: the second run finds the first run's path stored and
//! discards it first (the `run-twice-answers-the-same-path` case).

use std::fs::{File, TryLockError};
use std::path::Path;
use std::sync::Arc;

use gamelib_engine::config::game_settings;
use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::builders::env::{setup_wine_env_vars, verify_wine_prefix};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::json::{to_settings_bytes, Json};
use gamelib_wine::wine_cmd::env::{EnvSnapshot, GameSettingsView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::Value;

use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::disk::read_json;
use crate::launch::{get_game_info, is_native_of};
use crate::library;
use crate::runner::{run_legendary, RunOptions, SeamFuture};

/// The fixed text of an op that could not finish where the TS rejected (a Wine prefix that could not be made, a metadata
/// file it could not read, a run that could not start answers its own fixed text).
pub const FAILED: &str = "legendary_default_save_path:failed";

/// The Wine facts of a title that is not native: what `launcher.verifyWinePrefix(await game.getSettings())` and
/// `launcher.setupWineEnvVars(await game.getSettings())` answered in the TS. The production seam is
/// [`LaunchSavePathWine`]; a test scripts one (the Wine environment of a real host is the host's own). A failure is a
/// fixed category, never an OS text or a path.
pub trait SavePathWine: Send + Sync {
    /// Makes the title's Wine prefix when it is missing.
    fn verify_prefix<'a>(
        &'a self,
        app_name: &'a str,
        host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<(), String>>;

    /// The Wine environment variables the run is given, in the order they are set.
    fn env<'a>(
        &'a self,
        app_name: &'a str,
        host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, String>>;
}

/// The production Wine seam: the launch crate's prefix check and environment builder over the title's own settings.
pub struct LaunchSavePathWine {
    launch: Arc<LaunchCtx>,
}

impl LaunchSavePathWine {
    pub fn new(launch: Arc<LaunchCtx>) -> LaunchSavePathWine {
        LaunchSavePathWine { launch }
    }

    /// `game.getSettings()` as the wine crate reads it.
    fn settings(&self, app_name: &str) -> Result<GameSettingsView, String> {
        let settings = game_settings(
            &self.launch.engine,
            &self.launch.engine.settings_facts,
            app_name,
        );
        serde_json::from_value(Value::Object(settings)).map_err(|_| "settings-unreadable".into())
    }
}

/// The Darwin kernel release (`os.release()` on macOS, `24.1.0`), which `validWine` compares to 23 (Sonoma, Darwin 23) for a
/// toolkit. `None` off macOS (the wine crate ignores it there) or when `uname` fails.
#[cfg(target_os = "macos")]
fn darwin_release() -> Option<String> {
    // SAFETY: `uname` fills the zeroed struct it is given; `release` is a NUL-terminated C string.
    let mut info: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut info) } != 0 {
        return None;
    }
    let release = unsafe { std::ffi::CStr::from_ptr(info.release.as_ptr()) };
    Some(release.to_string_lossy().into_owned())
}

#[cfg(not(target_os = "macos"))]
fn darwin_release() -> Option<String> {
    None
}

/// The process facts the wine builders read: the runner host's environment and, on macOS, the Darwin release a toolkit is
/// checked against (without it the wine crate treats a toolkit as not recent enough, which the TS never did).
fn wine_host(host: &RunnerHost) -> WineHost {
    WineHost {
        env: EnvSnapshot::new(host.env.clone()),
        darwin_release: darwin_release(),
        ..WineHost::default()
    }
}

impl SavePathWine for LaunchSavePathWine {
    fn verify_prefix<'a>(
        &'a self,
        app_name: &'a str,
        host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let settings = self.settings(app_name)?;
            verify_wine_prefix(&self.launch, &settings, &wine_host(host))
                .await
                .map(|_| ())
        })
    }

    fn env<'a>(
        &'a self,
        app_name: &'a str,
        host: &'a RunnerHost,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, String>> {
        Box::pin(async move {
            let settings = self.settings(app_name)?;
            Ok(
                setup_wine_env_vars(&self.launch, &settings, None, &wine_host(host))
                    .into_iter()
                    .collect(),
            )
        })
    }
}

/// A JS template literal's text of a value that may be `undefined`.
fn js_text(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// Why a stored save path could not be discarded.
#[derive(Debug, PartialEq, Eq)]
enum DiscardError {
    /// legendary holds the lock: an install, an update or a move is running and will rewrite the file.
    Busy,
    Failed,
}

/// Takes the lock legendary takes before it changes `installed.json`: `FileLock('installed.json.lock')` of Python's
/// `filelock`, which is `flock` on Unix and a lock on the first byte on Windows. `File::try_lock` is `flock` and a lock on
/// the whole file, so each side sees the other's. Never waits: legendary holds it for a whole install. The lock ends when
/// the file is dropped; the lock file stays, as legendary leaves it.
fn lock_installed(path: &Path) -> Result<File, DiscardError> {
    let mut lock_path = path.as_os_str().to_owned();
    lock_path.push(".lock");
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|_| DiscardError::Failed)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(DiscardError::Busy),
        Err(TryLockError::Error(_)) => Err(DiscardError::Failed),
    }
}

/// `installedJsonData[appName].save_path = null`, written back with `JSON.stringify(data, undefined, '  ')`. `Err` is
/// anything the TS `try` caught: a file that is not there or not JSON, an entry that is not an object (the TS threw a
/// `TypeError`), a write that failed. The file is read and written under legendary's own lock, so a title legendary is
/// recording at that moment is never lost.
fn discard_stored_save_path(path: &Path, app_name: &str) -> Result<(), DiscardError> {
    if !path.exists() {
        return Err(DiscardError::Failed);
    }
    let _lock = lock_installed(path)?;
    let mut data = read_json(path).map_err(|_| DiscardError::Failed)?;
    let Json::Obj(entries) = &mut data else {
        return Err(DiscardError::Failed);
    };
    let Some(Json::Obj(entry)) = entries.get_mut(app_name) else {
        return Err(DiscardError::Failed);
    };
    entry.insert_js("save_path", Json::Null);
    write_atomic(path, &to_settings_bytes(&data), Durability::Synced)
        .map_err(|_| DiscardError::Failed)
}

/// `getDefaultLegendarySavePath(deps, appName)`. `Err` is where the TS rejected: a metadata file or a Wine prefix it
/// could not make, a run that could not start (the op's fixed text), or an entry that has gone from the library.
pub async fn default_save_path(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<String, String> {
    let info = get_game_info(ctx, app_name).map_err(|_| FAILED.to_string())?;
    ctx.log(
        Level::Info,
        &format!(
            "Computing save path for save folder {}",
            js_text(info.get("save_folder"))
        ),
    );
    if info.get("save_path").is_some_and(js_truthy) {
        ctx.log(
            Level::Debug,
            "Legendary has a save path stored, discarding it",
        );
        if let Err(error) = discard_stored_save_path(&ctx.paths.installed_json, app_name) {
            ctx.log(
                Level::Error,
                match error {
                    DiscardError::Busy => {
                        "Failed to discard save path: legendary is changing the installed games"
                    }
                    DiscardError::Failed => "Failed to discard save path",
                },
            );
            return Ok(js_text(info.get("save_path")));
        }
    }

    // `game.isNative()` reads the entry again.
    let native_info = get_game_info(ctx, app_name).map_err(|_| FAILED.to_string())?;
    let native = is_native_of(ctx, &native_info);
    if !native {
        ctx.save_path_wine()
            .verify_prefix(app_name, host)
            .await
            .map_err(|_| FAILED.to_string())?;
    }

    ctx.log(
        Level::Info,
        &format!("Computing default save path for {app_name}"),
    );
    let env = if native {
        Vec::new()
    } else {
        ctx.save_path_wine()
            .env(app_name, host)
            .await
            .map_err(|_| FAILED.to_string())?
    };
    let command = LegendaryCommand::sync_saves(app_name)
        .flag("--skip-upload")
        .flag("--skip-download")
        .flag("--accept-path");
    run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(format!("{app_name}-savePath")),
            log_message_prefix: Some("Getting default save path".to_string()),
            env,
            // The TS had no bound on this network call; a run silent for the library read bound (D-51) is ended, so the op cannot hang.
            idle_timeout: Some(library::ReadBounds::DEFAULT.idle),
            ..Default::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await
    .map_err(|e| e.text().to_string())?;

    // `sync-saves --accept-path` rewrote `save_path` into `installed.json` on disk, but the entry merges its install
    // fields from the installed set, which only a refresh rebuilds (quick task 260912-qop, 260912-rvv). The forced read does
    // that refresh, and keeps the set when the file cannot be read.
    let reloaded = library::game_info(ctx, app_name, true).map_err(|_| FAILED.to_string())?;
    let Some(reloaded) = reloaded else {
        return Err(FAILED.to_string());
    };
    let new_save_path = reloaded.get("save_path").map(Json::to_value);
    if !new_save_path.as_ref().is_some_and(js_truthy) {
        ctx.log(
            Level::Error,
            &format!("Unable to compute default save path for {app_name}"),
        );
        return Ok(String::new());
    }
    ctx.log(Level::Info, "Computed save path");
    Ok(js_text(new_save_path.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_with(text: &str) -> (gamelib_testutil::FakeHome, std::path::PathBuf) {
        let home = gamelib_testutil::FakeHome::new("legendary-save-path-");
        let path = home.root().join("installed.json");
        std::fs::write(&path, text).unwrap();
        (home, path)
    }

    /// 91.2-09: the run carries the D-51 idle bound, so a sync that goes silent is ended instead of holding the op (and the dialog)
    /// for ever. The goldens never go silent for 120 s, so they cannot show it; the source does.
    /// 91.2-09 (carry-forward from 91.2-07): the wine host carries the Darwin release on macOS, so a toolkit is judged as the TS judged
    /// it, and nothing off macOS.
    #[test]
    fn the_wine_host_carries_the_darwin_release_on_macos_only() {
        let host = wine_host(&RunnerHost::default());
        if cfg!(target_os = "macos") {
            let release = host.darwin_release.expect("uname answers on macOS");
            assert!(release.split('.').next().unwrap().parse::<u64>().is_ok());
        } else {
            assert_eq!(host.darwin_release, None);
        }
    }

    #[test]
    fn the_run_carries_the_idle_bound() {
        let source = include_str!("save_path.rs");
        let production = &source[..source.find("#[cfg(test)]").unwrap()];
        assert_eq!(
            production
                .matches("idle_timeout: Some(library::ReadBounds::DEFAULT.idle)")
                .count(),
            1
        );
    }

    #[test]
    fn the_discard_nulls_the_path_and_writes_what_json_stringify_wrote() {
        let (_home, path) = file_with(
            "{\n \"A\": { \"title\": \"T\", \"save_path\": \"/old\", \"n\": 1.50 },\n \"B\": {\"save_path\": \"/b\"} }\n",
        );
        discard_stored_save_path(&path, "A").unwrap();
        // Two-space indent, keys in place, no trailing newline, the other entry untouched.
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "{\n  \"A\": {\n    \"title\": \"T\",\n    \"save_path\": null,\n    \"n\": 1.5\n  },\n  \"B\": {\n    \"save_path\": \"/b\"\n  }\n}"
        );
    }

    #[test]
    fn a_discard_that_cannot_be_done_leaves_the_file_as_it_was() {
        for text in [
            "{}",
            "[]",
            "null",
            "\"x\"",
            "{\"A\": null}",
            "{\"A\": 3}",
            "not json",
        ] {
            let (_home, path) = file_with(text);
            assert!(discard_stored_save_path(&path, "A").is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        let home = gamelib_testutil::FakeHome::new("legendary-save-path-");
        assert!(discard_stored_save_path(&home.root().join("absent.json"), "A").is_err());
    }

    /// 91.2 review WR-03: legendary holds this lock for the whole of an install, and rewrites the file at its end.
    #[test]
    fn a_discard_leaves_the_file_alone_while_legendary_holds_its_lock() {
        let text = "{\"A\": {\"save_path\": \"/old\"}}";
        let (_home, path) = file_with(text);
        let holder = lock_installed(&path).unwrap();
        assert_eq!(
            discard_stored_save_path(&path, "A"),
            Err(DiscardError::Busy)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        drop(holder);
        assert_eq!(discard_stored_save_path(&path, "A"), Ok(()));
        // The discard let go of the lock, so legendary can take it for the run that follows.
        assert!(lock_installed(&path).is_ok());
        assert!(path.with_file_name("installed.json.lock").exists());
    }

    #[test]
    fn a_missing_or_odd_value_is_its_js_text() {
        assert_eq!(js_text(None), "undefined");
        assert_eq!(js_text(Some(&Value::String("x".into()))), "x");
        assert_eq!(js_text(Some(&Value::String(String::new()))), "");
        assert_eq!(js_text(Some(&serde_json::json!(3))), "3");
    }
}
