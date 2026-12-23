//! The runner's `errorHandler` and `askForceUninstall` (88.2-09, D-02), ported from `utils.ts`.
//!
//! A runner command's output (or the message of one that failed) is read for the few failures the user
//! can act on: a game folder that is gone asks whether to remove the game from the installed list, and the
//! reach into the TS manager that does it is [`ManagerHooks::force_uninstall`] (D-26). The question goes
//! through the answered-dialog seam of the prepare steps ([`crate::prepare::dialogs::ask`]), so a context
//! with no dialog source (the CLI, a headless run) answers it as a dismissal, which is "No" (the CR-04
//! fail-safe, T-88.2-13): nothing is ever uninstalled without a click on "Yes".
//!
//! [`error_handler`] is what `call_runner` calls fire and forget (see [`handle_in_background`]).
//!
//! `call_runner` also keeps [`HandlerVerdict::of`] each text it hands on, so the launch that started the run
//! knows whether the user has heard about it ([`did_not_start_dialog_due`], G-92.2-2).

use serde_json::{Map, Value};

use crate::ctx::LaunchCtx;
use crate::prepare::dialogs;
use crate::runner::RunnerName;

/// What [`error_handler`] does with a text, weakest first, so `max` keeps the strongest of a run's texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HandlerVerdict {
    /// Nothing to say about it.
    Nothing,
    /// A text not worth a dialog of its own. It says nothing about whether the run started.
    Ignored,
    /// A dialog, or the force-uninstall question.
    Shown,
}

impl HandlerVerdict {
    /// The verdict of `error` for a run of `app_name`: the branch [`error_handler`] takes for it.
    pub fn of(error: &str, app_name: &str) -> HandlerVerdict {
        match branch_of(error, app_name) {
            Branch::Empty | Branch::Other => HandlerVerdict::Nothing,
            Branch::Ignored => HandlerVerdict::Ignored,
            Branch::ForceUninstall | Branch::LegendaryError | Branch::Credentials => {
                HandlerVerdict::Shown
            }
        }
    }
}

/// The branch [`error_handler`] takes for a text, read by it and by [`HandlerVerdict::of`] so the two cannot
/// drift.
enum Branch {
    Empty,
    /// The ignore list, and a Legendary `MemoryError` traceback.
    Ignored,
    ForceUninstall,
    LegendaryError,
    Credentials,
    Other,
}

/// The TS order: the first rule that matches decides.
fn branch_of(error: &str, app_name: &str) -> Branch {
    if error.is_empty() {
        Branch::Empty
    } else if IGNORE.iter().any(|ignored| error.contains(ignored)) {
        Branch::Ignored
    } else if error.contains("appears to be deleted") && !app_name.is_empty() {
        Branch::ForceUninstall
    } else if is_legendary_py_error(error) {
        if error.contains("MemoryError: ") {
            Branch::Ignored
        } else {
            Branch::LegendaryError
        }
    } else if error.contains("No saved credentials") {
        Branch::Credentials
    } else {
        Branch::Other
    }
}

/// The bound inside which a run that ended with an error is taken as never having started: the same 15 s as
/// `DIRECT_LAUNCH_EARLY_EXIT_MS` of a direct Steam launch.
pub const LAUNCH_EARLY_FAILURE_MS: u64 = 15_000;

/// Whether a launch whose run ended with an error after `elapsed_ms` says the game did not start: only inside
/// [`LAUNCH_EARLY_FAILURE_MS`], and only when the user has not heard about it. An ignored text (a dependency warning, say) can
/// sit beside the real failure anywhere in the output, so it does not silence this (92.2 review IN-27).
pub fn did_not_start_dialog_due(verdict: HandlerVerdict, elapsed_ms: u64) -> bool {
    verdict != HandlerVerdict::Shown && elapsed_ms < LAUNCH_EARLY_FAILURE_MS
}

/// The dialog of a launch of `title` that did not start (`gamelib:box.error.launch.didNotStart`, G-92.2-2), under the
/// title of an aborted launch.
pub fn show_did_not_start_dialog(ctx: &LaunchCtx, title: &str) {
    let i18n = &ctx.engine.i18n;
    let heading = i18n.t("box.error.launchAborted", "Launch aborted", &Map::new());
    let mut params = Map::new();
    params.insert("title".to_string(), Value::String(title.to_string()));
    let message = i18n.t(
        "gamelib:box.error.launch.didNotStart",
        "{{title}} didn't start. Check the launch log (Settings > Logs).",
        &params,
    );
    show_error_modal(ctx, &heading, &message);
}

/// The index of the "Yes" button, the one destructive answer.
const YES: usize = 1;

/// The title a notice or dialog names a game by (`resolveTitleForGame`), shared by the force-uninstall dialog and the
/// funnel's join notice (quick 261128-dtf): the manager's title for the game, the app name when there are no hooks,
/// when the hook fails or when it answers an empty string (an empty title counts as absent).
pub(crate) async fn title_for(ctx: &LaunchCtx, runner: RunnerName, app_name: &str) -> String {
    let Some(hooks) = &ctx.hooks else {
        return app_name.to_string();
    };
    match hooks.game_title(runner, app_name).await {
        Ok(title) if !title.is_empty() => title,
        _ => app_name.to_string(),
    }
}

/// `askForceUninstall`: asks whether to remove a game whose folder is gone from the installed list, and
/// removes it through the hook on "Yes". Answers the index of the clicked button, or `None` for a dismissal
/// (an Esc, a closed window, a dialog that could not be shown, or a context with no dialog source), which is
/// answered like "No": the hook is called only for index 1 (T-88.2-13).
pub async fn ask_force_uninstall(
    ctx: &LaunchCtx,
    runner: RunnerName,
    app_name: &str,
) -> Option<usize> {
    let title = title_for(ctx, runner, app_name).await;
    let none = Map::new();
    let i18n = &ctx.engine.i18n;
    let message = i18n.t(
        "box.error.folder-not-found.title",
        "Game folder appears to be deleted, do you want to remove the game from the installed list?",
        &none,
    );
    let buttons = [
        i18n.t("box.no", "No", &none),
        i18n.t("box.yes", "Yes", &none),
    ];
    let answer = dialogs::ask(ctx, &title, &message, &buttons).await;
    if answer == Some(YES) {
        if let Some(hooks) = &ctx.hooks {
            if hooks.force_uninstall(runner, app_name).await.is_err() {
                if let Some(log) = &ctx.engine.log {
                    log.error(&format!("forceUninstall hook failed ({})", runner.as_str()));
                }
            }
        }
    }
    answer
}

/// Texts a run's output may hold that are never worth a dialog: the macOS false alarm when no CrossOver is
/// found, and the zipapp Legendary's dependency warning.
const IGNORE: [&str; 2] = [
    "IndexError: list index out of range",
    "RequestsDependencyWarning",
];

/// The JavaScript regex `/legendary.*\.py/`: the word, then `.py` later on the same line. `.` matches
/// everything but a line terminator (LF, CR, U+2028, U+2029), so the `.py` must come before the next one.
fn is_legendary_py_error(error: &str) -> bool {
    error.match_indices("legendary").any(|(at, word)| {
        let rest = &error[at + word.len()..];
        let line = rest
            .find(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map_or(rest, |end| &rest[..end]);
        line.contains(".py")
    })
}

/// Shows an in-app error modal (`showDialogBoxModalAuto`: the main window is raised first, the frame carries
/// no buttons and no acknowledgement id). A context with no UI shows nothing.
fn show_error_modal(ctx: &LaunchCtx, title: &str, message: &str) {
    let Some(ui) = ctx.engine.ui.as_deref() else {
        return;
    };
    ui.raise_main_window();
    ui.show_dialog(title, message, "ERROR", "");
}

/// `errorHandler`: reads `error` (the joined output of a finished run, or the message of one that failed)
/// for what the user should hear about, in the TS order: an empty error and the ignore list return; a game
/// folder that is gone (with an app name) asks [`ask_force_uninstall`]; a `legendary ... .py` traceback shows
/// the generic Legendary error unless it is a `MemoryError`; expired credentials show their message.
pub async fn error_handler(ctx: &LaunchCtx, error: &str, app_name: &str, runner: RunnerName) {
    let plat = if runner == RunnerName::Legendary {
        "Legendary (Epic Games)"
    } else {
        runner.as_str()
    };
    let i18n = &ctx.engine.i18n;
    match branch_of(error, app_name) {
        Branch::Empty | Branch::Ignored | Branch::Other => {}
        Branch::ForceUninstall => {
            ask_force_uninstall(ctx, runner, app_name).await;
        }
        Branch::LegendaryError => {
            let mut params = Map::new();
            params.insert("error".to_string(), Value::String(error.to_string()));
            params.insert("newline".to_string(), Value::String("\n".to_string()));
            // The escaping `t` is deliberate: the renderer's MessageBoxModal shows this ERROR frame, and its
            // decodeHTML turns the entities back into text, so escape then decode shows the error exactly.
            // `t_unescaped` would let that decode rewrite an error holding `&amp;` or a query string such as
            // `&region=`. Pinned by the `*-with-markup` goldens and
            // MessageBoxModal/__tests__/errorFrameDecode.test.tsx (quick 261204-5ky).
            let message = i18n.t(
                "box.error.legendary.generic",
                "An error has occurred! Try to Logout and Login on your Epic account. {{newline}}  {{error}}",
                &params,
            );
            show_error_modal(ctx, plat, &message);
        }
        Branch::Credentials => {
            let message = i18n.t(
                "box.error.credentials.message",
                "Your Crendentials have expired, Logout and Login Again!",
                &Map::new(),
            );
            show_error_modal(ctx, plat, &message);
        }
    }
}

/// Runs [`error_handler`] without making the caller wait: the TS called it without `await`. The task holds
/// a shutdown registrant for its lifetime and gives way to the app shutdown.
pub fn handle_in_background(ctx: &LaunchCtx, error: &str, app_name: &str, runner: RunnerName) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let ctx = ctx.clone();
    let error = error.to_string();
    let app_name = app_name.to_string();
    runtime.spawn(async move {
        let _registrant = ctx.engine.shutdown.register("launch-error-handler");
        let token = ctx.engine.shutdown.token();
        tokio::select! {
            biased;
            _ = token.cancelled() => {}
            _ = error_handler(&ctx, &error, &app_name, runner) => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_engine::testing::{RecordingUi, UiEvent};
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;

    use super::*;
    use crate::prepare::dialogs::testing::ScriptedDialogs;

    #[test]
    fn the_legendary_rule_is_the_js_regex_with_dot_stopping_at_a_line_end() {
        for (text, want) in [
            ("legendary/cli.py", true),
            ("legendary.py", true),
            ("a legendary b .py c", true),
            ("legendary\ncli.py", false),
            ("legendary\rcli.py", false),
            ("legendary\u{2028}cli.py", false),
            ("cli.py then legendary", false),
            ("legendary only", false),
            ("legendary no\n legendary yes.py", true),
            ("", false),
        ] {
            assert_eq!(is_legendary_py_error(text), want, "{text:?}");
        }
    }

    /// Every branch of [`error_handler`]: the text, the app name it is judged for and the verdict.
    const VERDICTS: [(&str, &str, HandlerVerdict); 10] = [
        (
            "Game folder appears to be deleted",
            "app",
            HandlerVerdict::Shown,
        ),
        (
            "File \"legendary/cli.py\", line 1, in main",
            "app",
            HandlerVerdict::Shown,
        ),
        ("No saved credentials", "app", HandlerVerdict::Shown),
        (
            "IndexError: list index out of range",
            "app",
            HandlerVerdict::Ignored,
        ),
        (
            "RequestsDependencyWarning: urllib3",
            "app",
            HandlerVerdict::Ignored,
        ),
        (
            "File \"legendary/cli.py\"\nMemoryError: ",
            "app",
            HandlerVerdict::Ignored,
        ),
        ("", "app", HandlerVerdict::Nothing),
        (
            "Game folder appears to be deleted",
            "",
            HandlerVerdict::Nothing,
        ),
        ("Process exited with code 1", "app", HandlerVerdict::Nothing),
        ("wine: could not load", "app", HandlerVerdict::Nothing),
    ];

    /// A context whose UI records and whose questions are answered "No".
    fn ctx_over(home: &FakeHome, ui: Arc<RecordingUi>, dialogs: Arc<ScriptedDialogs>) -> LaunchCtx {
        let root = home.root().to_path_buf();
        let app_folder = root.join("app");
        let engine = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                Platform::Linux,
                EnginePaths {
                    tools_path: app_folder.join("tools"),
                    user_data: app_folder.clone(),
                    app_folder: app_folder.clone(),
                    user_home: root.clone(),
                    temp: root.join("tmp"),
                },
                Shutdown::new(),
            )
            .with_ui(ui),
        );
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "0",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), app_folder.join("tools")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: app_folder.clone(),
                user_data: app_folder,
                temp: root.join("tmp"),
                public_dir: None,
            },
            "0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        LaunchCtx::new(engine, knownfix, wine, info).with_dialogs(dialogs)
    }

    #[tokio::test]
    async fn the_verdict_is_shown_exactly_when_the_handler_shows_something() {
        for (text, app_name, want) in VERDICTS {
            assert_eq!(HandlerVerdict::of(text, app_name), want, "{text:?}");
            let home = FakeHome::new("launch-handler-verdict-");
            let ui = Arc::new(RecordingUi::new());
            let dialogs = Arc::new(ScriptedDialogs::new(vec![Some(0)]));
            let ctx = ctx_over(&home, ui.clone(), dialogs.clone());
            error_handler(&ctx, text, app_name, RunnerName::Gog).await;
            let modal = ui
                .events()
                .iter()
                .any(|event| matches!(event, UiEvent::ShowDialog { .. }));
            assert_eq!(
                modal || !dialogs.asked().is_empty(),
                want == HandlerVerdict::Shown,
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_verdict_is_never_weaker_than_one_it_is_merged_with() {
        assert!(HandlerVerdict::Shown > HandlerVerdict::Ignored);
        assert!(HandlerVerdict::Ignored > HandlerVerdict::Nothing);
    }

    #[test]
    fn the_did_not_start_dialog_is_due_inside_the_bound_unless_the_handler_spoke() {
        assert_eq!(LAUNCH_EARLY_FAILURE_MS, 15_000);
        assert!(did_not_start_dialog_due(HandlerVerdict::Nothing, 0));
        assert!(did_not_start_dialog_due(HandlerVerdict::Nothing, 14_999));
        assert!(!did_not_start_dialog_due(HandlerVerdict::Nothing, 15_000));
        assert!(!did_not_start_dialog_due(HandlerVerdict::Shown, 0));
        assert!(did_not_start_dialog_due(HandlerVerdict::Ignored, 0));
        assert!(!did_not_start_dialog_due(HandlerVerdict::Ignored, 15_000));
    }
}
