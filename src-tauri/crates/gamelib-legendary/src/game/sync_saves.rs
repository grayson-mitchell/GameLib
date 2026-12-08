//! `LegendaryGame.syncSaves` (games.ts 927-961): `legendary sync-saves <app> <arg> --save-path <path> -y`.
//!
//! No path answers `No path provided.` (and logs why) without running anything. Otherwise the run is under the app name's
//! abort id with the message prefix `Syncing saves for <title>` and no log writer, and it is observed: everything legendary
//! prints, on either pipe and in the order it arrived, is the answer, whatever the run's result was. A failed run is
//! logged (`Failed to sync saves for <app>: <error>`) and still answers what it printed.
//!
//! The ops are the ones the 91.1 `ManagerHooks` implementation (the launch funnel's cloud-save sync) and the renderer's
//! `syncSaves` channel call.
//!
//! `arg` is a parameter of the command, placed right after the app name exactly as the TS object literal did, and it is
//! one of legendary's five sync options ([`SYNC_FLAGS`]). The TypeScript let the renderer's 64-character string name any
//! legendary flag (a word that starts with `-` is a flag, anything else is dropped by the argument builder, `--save-path`
//! replaced the path option's place); 91.1-16 closes that (`golden/flows/deltas.json`,
//! `legendary-sync-saves-arg-can-name-any-legendary-flag`), and the renderer channel's schema is the same closed set
//! (`runnerMisc.ts`).

use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_log::Level;

use super::game_view;
use crate::command::{LegendaryCommand, ParamValue};
use crate::ctx::LegendaryCtx;
use crate::runner::{run_legendary, RunOptions};

/// The answer of a sync with no path.
pub const NO_PATH: &str = "No path provided.";

/// The options legendary's `sync-saves` takes for the direction of a sync. The launch funnel sends the first two, the
/// renderer the first four, and `--accept-path` is the fifth legendary has.
pub const SYNC_FLAGS: [&str; 5] = [
    "--skip-upload",
    "--skip-download",
    "--force-upload",
    "--force-download",
    "--accept-path",
];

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

/// Whether `arg` is one of the sync options ([`SYNC_FLAGS`]) and nothing else: no other flag, no word with a space, no
/// word that would replace one of the command's own keys.
pub fn is_sync_flag(arg: &str) -> bool {
    SYNC_FLAGS.contains(&arg)
}

/// The command object's parameters in the order the TS object literal set them: `[arg]: true`, `--save-path`, `-y`.
fn params(arg: &str, path: &str) -> Vec<(String, ParamValue)> {
    let mut out: Vec<(String, ParamValue)> = vec![(arg.to_string(), ParamValue::Flag(true))];
    for (key, value) in [
        ("--save-path", ParamValue::Text(path.to_string())),
        ("-y", ParamValue::Flag(true)),
    ] {
        match out.iter_mut().find(|(existing, _)| existing == key) {
            Some(slot) => slot.1 = value,
            None => out.push((key.to_string(), value)),
        }
    }
    out
}

/// `LegendaryGame.syncSaves`. `path` is empty or an absolute path, and `arg` is one of [`SYNC_FLAGS`] (the op checked
/// them). `Err` is where the TS rejected: a metadata file it could not read, or a run
/// that could not start (a fixed text).
pub async fn sync_saves(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    arg: &str,
    path: &str,
) -> Result<String, String> {
    if path.is_empty() {
        ctx.log(
            Level::Error,
            "No path provided for SavesSync, check your settings!",
        );
        return Ok(NO_PATH.to_string());
    }

    let title = game_view(ctx, app_name)
        .map_err(|_| "legendary_sync_saves:failed".to_string())?
        .title;
    let mut command = LegendaryCommand::sync_saves(app_name);
    command.params = params(arg, path);

    let collect = Arc::new(Collect::default());
    let sink: Arc<dyn OutputSink> = collect.clone();
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Syncing saves for {title}")),
            log_targets: Vec::new(),
            observe: true,
            skip_error_handler: false,
            ..Default::default()
        },
        host,
        sink,
    )
    .await
    .map_err(|e| e.text().to_string())?;

    if let Some(error) = &res.error {
        ctx.log(
            Level::Error,
            &format!("Failed to sync saves for {app_name}: {error}"),
        );
    }
    let output = collect
        .out
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(arg: &str) -> Vec<String> {
        let mut command = LegendaryCommand::sync_saves("App");
        command.params = params(arg, "/saves");
        command.to_argv().unwrap()
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn only_the_five_sync_options_are_sync_flags() {
        for flag in SYNC_FLAGS {
            assert!(is_sync_flag(flag), "{flag}");
        }
        for other in [
            "--force",
            "--save-path",
            "-y",
            "--skip-upload --skip-download",
            "skip-upload",
            "subcommand",
            "appName",
            "",
        ] {
            assert!(!is_sync_flag(other), "{other:?}");
        }
    }

    #[test]
    fn the_arg_comes_right_after_the_app_name() {
        assert_eq!(
            argv("--skip-upload"),
            words(&[
                "sync-saves",
                "App",
                "--skip-upload",
                "--save-path",
                "/saves",
                "-y"
            ])
        );
    }

    #[test]
    fn an_arg_without_a_dash_is_dropped() {
        assert_eq!(
            argv("skip-upload"),
            words(&["sync-saves", "App", "--save-path", "/saves", "-y"])
        );
    }

    #[test]
    fn an_arg_naming_the_path_option_keeps_its_place_and_takes_the_path() {
        assert_eq!(
            argv("--save-path"),
            words(&["sync-saves", "App", "--save-path", "/saves", "-y"])
        );
    }

    #[test]
    fn an_arg_of_the_yes_flag_is_still_one_flag_and_keeps_its_place() {
        assert_eq!(
            argv("-y"),
            words(&["sync-saves", "App", "-y", "--save-path", "/saves"])
        );
    }

    #[test]
    fn an_arg_with_a_space_is_one_word() {
        assert_eq!(
            argv("--skip-upload --skip-download")[2],
            "--skip-upload --skip-download"
        );
    }
}
