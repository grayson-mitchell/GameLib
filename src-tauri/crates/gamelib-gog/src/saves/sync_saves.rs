//! `GOGGame.syncSaves` (`games.ts` 1123-1184): one `gogdl save-sync` per save location, each remembering the timestamp gogdl
//! printed.
//!
//! The steps, in the TS order (every one is pinned by a `golden/saves` `sync--` case, 92-12, D-13):
//!
//! 0. the direction word is one of the four [`SYNC_FLAGS`] and nothing else, checked before anything runs (quirk (d) fixed:
//!    the TS passed any string of up to 64 characters to gogdl as one argv word, `golden/saves/deltas.json`,
//!    `gog-sync-saves-arg-is-a-closed-set`);
//! 1. no location list answers `Unable to sync saves, gogSaves is undefined`; no credentials, `Unable to sync saves, no
//!    credentials`; a title with no install platform, `Unable to sync saves, game info not found` (these are answers, not
//!    errors, as the TS returned them);
//! 2. per location: the stored timestamp (`<app>.<name>` in `saveTimestamps.json`, `'0'` when none) goes to gogdl as `--ts`,
//!    the run is under the app's abort id with the message prefix `Syncing saves for <title>` and is observed;
//! 3. a failed run logs `Failed to sync saves for <app> <error>`; a non-empty stdout is the timestamp gogdl reached and is
//!    stored, **whether or not the run failed** (quirk (a), kept: gogdl logs to stderr and prints only the timestamp, and the
//!    runner's settle empties the stdout of a failed run, so nothing is stored after one);
//! 4. the answer is everything gogdl printed, on either pipe, in the order it arrived.
//!
//! A timestamp write the store refuses (a corrupt `saveTimestamps.json` opens read-only, 92-14) is survived: one fixed warning,
//! the sync carries on and the next run starts from the stored value, where the TS reset the file and wrote on.

use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;

use super::SaveLocation;
use crate::auth::credentials;
use crate::command::{GogdlCommand, SaveSyncArgs, SaveSyncFlag};
use crate::ctx::GogCtx;
use crate::library::log;
use crate::library::reads::game_info_or_stub;
use crate::parse::js;
use crate::runner::{run_gogdl, RunOptions};
use crate::stores::{store, GogStore};

/// The fixed text of an op that could not finish where the TS rejected (a run that could not start).
pub const FAILED: &str = "gog_sync_saves:failed";

/// The fixed text of an argument the op refuses.
pub const BAD_ARGS: &str = "gog_sync_saves:bad-args";

/// What the run printed (`onOutput: (output) => (fullOutput += output)`).
#[derive(Default)]
struct Collect {
    out: Mutex<String>,
}

impl OutputSink for Collect {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.out
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_str(text);
    }
}

/// The four directions gogdl's `save-sync` takes, the words the renderer's sync select sends (`syncDirection` in `runnerMisc.ts`).
pub const SYNC_FLAGS: [&str; 4] = [
    "--skip-upload",
    "--skip-download",
    "--force-download",
    "--force-upload",
];

/// Whether `arg` is one of the [`SYNC_FLAGS`] and nothing else: not the empty word, no other flag, no word with a space.
pub fn is_sync_flag(arg: &str) -> bool {
    SYNC_FLAGS.contains(&arg)
}

/// The title as the library holds it (`gameInfo.title`), and the platform it is installed for.
fn title_and_platform(ctx: &GogCtx, app_name: &str) -> (String, Option<String>) {
    let info = game_info_or_stub(ctx, app_name);
    let title = info
        .get("title")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_string();
    let platform = info
        .get("install")
        .and_then(|install| install.get("platform"))
        .and_then(Json::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    (title, platform)
}

/// `GOGGame.syncSaves(arg, path, gogSaves)`. `locations` is `None` when the caller has none (the TS `undefined`). `Err` is where
/// the TS rejected: a run that could not start (a fixed text), or a direction outside [`SYNC_FLAGS`] (`<op>:bad-args`).
pub async fn sync_saves(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    arg: &str,
    locations: Option<&[SaveLocation]>,
) -> Result<String, String> {
    let flag = is_sync_flag(arg)
        .then(|| SaveSyncFlag::from_word(arg))
        .flatten()
        .ok_or_else(|| BAD_ARGS.to_string())?;
    let Some(locations) = locations else {
        return Ok("Unable to sync saves, gogSaves is undefined".to_string());
    };
    if credentials::get(ctx, host).await.is_none() {
        return Ok("Unable to sync saves, no credentials".to_string());
    }
    let (title, platform) = title_and_platform(ctx, app_name);
    let Some(platform) = platform else {
        return Ok("Unable to sync saves, game info not found".to_string());
    };
    let timestamps = store(ctx, GogStore::SaveTimestamps).ok();

    let mut full_output = String::new();
    for location in locations {
        let key = format!("{app_name}.{}", location.name);
        let ts = timestamps
            .as_ref()
            .and_then(|stored| stored.get(&key))
            .and_then(|value| value.as_str().map(str::to_string))
            .unwrap_or_else(|| "0".to_string());
        let command = GogdlCommand::SaveSync(SaveSyncArgs {
            location: location.location.clone(),
            app: app_name.to_string(),
            os: platform.clone(),
            ts,
            name: location.name.clone(),
            flag: Some(flag),
        });
        log(
            ctx,
            Prefix::Gog,
            Level::Info,
            &format!("Syncing saves for {title}"),
        );
        let collect = Arc::new(Collect::default());
        let sink: Arc<dyn OutputSink> = collect.clone();
        let res = run_gogdl(
            ctx,
            &command,
            RunOptions {
                abort_id: Some(app_name.to_string()),
                log_message_prefix: Some(format!("Syncing saves for {title}")),
                observe: true,
                ..Default::default()
            },
            host,
            sink,
        )
        .await
        .map_err(|_| FAILED.to_string())?;
        full_output.push_str(&collect.out.lock().unwrap_or_else(|e| e.into_inner()));

        if let Some(error) = &res.error {
            log(
                ctx,
                Prefix::Gog,
                Level::Error,
                &format!("Failed to sync saves for {app_name} {error}"),
            );
        }
        if !res.stdout.is_empty() {
            let stored = timestamps.as_ref().is_some_and(|file| {
                file.set(&key, Json::Str(js::trim(&res.stdout).to_string()))
                    .is_ok()
            });
            if !stored {
                log(
                    ctx,
                    Prefix::Gog,
                    Level::Warning,
                    &format!("Could not store the save timestamp of {app_name}"),
                );
            }
        }
    }
    Ok(full_output)
}

/// `syncStore.delete(id)`: drops every stored timestamp of `app_name` (the uninstall's). `true` when there were some. A store
/// that cannot be written is left as it is.
pub fn forget_timestamps(ctx: &GogCtx, app_name: &str) -> bool {
    store(ctx, GogStore::SaveTimestamps)
        .ok()
        .and_then(|file| file.remove(app_name).ok())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sync_directions_are_the_four_gogdl_reads() {
        assert_eq!(
            SYNC_FLAGS,
            [
                "--skip-upload",
                "--skip-download",
                "--force-download",
                "--force-upload"
            ]
        );
        for flag in SaveSyncFlag::ALL {
            assert!(is_sync_flag(flag.flag()), "{flag:?}");
        }
        assert_eq!(SYNC_FLAGS.len(), SaveSyncFlag::ALL.len());
    }

    #[test]
    fn nothing_but_a_direction_is_a_sync_flag() {
        for arg in [
            "",
            " ",
            "--skip-upload ",
            " --skip-upload",
            "--skip-upload --anything-at-all",
            "--accept-path",
            "--SKIP-UPLOAD",
            "skip-upload",
            "--skip-upload\n",
            "-y",
            "--",
        ] {
            assert!(!is_sync_flag(arg), "{arg:?}");
        }
    }
}
