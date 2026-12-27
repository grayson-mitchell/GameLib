//! What the user is told when a run has ended (the TS `processNotification`).

use gamelib_core::helper_output::FailCause;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::Map;

use crate::element::{self, DmStatus, Kind};
use crate::ports::{DownloadsCtx, RunOutcome};

/// The game's title: the live library's, else the one queued with `element`. `None` when neither has
/// one.
pub(crate) fn known_title(
    ctx: &DownloadsCtx,
    element: &Json,
    runner: &str,
    app: &str,
) -> Option<String> {
    ctx.host
        .game_title(runner, app)
        .filter(|title| !title.is_empty())
        .or_else(|| element::game_info_title(element).map(str::to_owned))
}

/// What the user is shown for a game: `known`, else the catalogue's text for a game nobody can name.
/// An app id is never shown.
pub(crate) fn shown_title(ctx: &DownloadsCtx, known: Option<String>) -> String {
    known.unwrap_or_else(|| {
        (ctx.catalog)().t_unescaped("gamelib:notify.unknownGame", "A game", &Map::new())
    })
}

/// Logs how `element`'s run ended and shows the notification for it, if it has one.
///
/// `paused` is whether the queue is paused now: an abort is then a pause, and otherwise a cancel.
/// Nothing is said for the GOG redistributables, and a completed Steam run gets its toast from
/// Steam's own poller.
pub fn process_notification(
    ctx: &DownloadsCtx,
    element: &Json,
    outcome: &RunOutcome,
    paused: bool,
) {
    let (Some(app), Some(runner)) = (element::app_name(element), element::runner(element)) else {
        return;
    };
    if outcome.unreported || (runner == "gog" && app == "gog-redist") {
        return;
    }
    let install = element::kind(element) == Some(Kind::Install);
    let action = if install { "Installation" } else { "Update" };
    let title = shown_title(ctx, known_title(ctx, element, runner, app));
    let notify = |key: &str, default: &str| {
        let body = (ctx.catalog)().t_unescaped(key, default, &Map::new());
        ctx.host.notify(&title, &body);
    };
    // Each arm names its key in full, so a search for a key finds its use.
    let pick = |for_install: (&'static str, &'static str),
                for_update: (&'static str, &'static str)| {
        if install {
            for_install
        } else {
            for_update
        }
    };

    match outcome.status {
        DmStatus::Abort => {
            let (word, (key, default)) = if paused {
                (
                    "paused",
                    pick(
                        ("notify.install.paused", "Installation Paused"),
                        ("notify.update.paused", "Update Paused"),
                    ),
                )
            } else {
                (
                    "aborted",
                    pick(
                        ("notify.install.canceled", "Installation Canceled"),
                        ("notify.update.canceled", "Update Canceled"),
                    ),
                )
            };
            ctx.host
                .log(Level::Warning, &format!("{action} of {app} {word}!"));
            notify(key, default);
        }
        // A refused run touched nothing: neither an install nor an update of it failed.
        DmStatus::Error if outcome.is_busy() => {
            ctx.host.log(
                Level::Warning,
                &format!("{action} of {app} refused: another operation is running for it"),
            );
            notify(
                "gamelib:notify.operationRunning",
                "Another operation is running for this game. Try again when it finishes.",
            );
        }
        DmStatus::Error => {
            ctx.host
                .log(Level::Warning, &format!("{action} of {app} failed!"));
            let (key, default) = match outcome.error.as_ref().and_then(|error| error.cause) {
                Some(FailCause::DiskFull) => pick(
                    (
                        "gamelib:notify.install.diskFull",
                        "Installation failed: the disk is full. Free some space, then try again.",
                    ),
                    (
                        "gamelib:notify.update.diskFull",
                        "Update failed: the disk is full. Free some space, then try again.",
                    ),
                ),
                Some(FailCause::Incomplete) => pick(
                    (
                        "gamelib:notify.install.incomplete",
                        "Installation failed: some files are missing or incomplete. Try again.",
                    ),
                    (
                        "gamelib:notify.update.incomplete",
                        "Update failed: some files are missing or incomplete. Try again.",
                    ),
                ),
                None => pick(
                    ("notify.install.failed", "Installation Failed"),
                    ("notify.update.failed", "Update Failed"),
                ),
            };
            notify(key, default);
        }
        DmStatus::Done => {
            if !element::is_steam_managed_externally(element) {
                let (key, default) = if outcome.unconfirmed {
                    pick(
                        (
                            "gamelib:notify.install.unconfirmed",
                            "Installed, but GameLib couldn't confirm that every file arrived. Use Verify on the game's page to check.",
                        ),
                        (
                            "gamelib:notify.update.unconfirmed",
                            "Updated, but GameLib couldn't confirm that every file arrived. Use Verify on the game's page to check.",
                        ),
                    )
                } else {
                    pick(
                        ("notify.install.finished", "Installation Finished"),
                        ("notify.update.finished", "Update Finished"),
                    )
                };
                notify(key, default);
            }
            if outcome.deferred_to_setup {
                ctx.host.log(
                    Level::Info,
                    &format!("{action} of {app} deferred to setup — nothing was installed"),
                );
            } else if outcome.handed_off_to_steam {
                ctx.host.log(
                    Level::Info,
                    &format!("{action} of {app} handed off to the Steam client"),
                );
                // The Steam client owns the update from here, so this claims no completion.
                if !install {
                    notify("notify.update.handedToSteam", "Update handed to Steam");
                }
            } else if outcome.unconfirmed {
                ctx.host.log(
                    Level::Warning,
                    &format!("{action} of {app} ended, but the store did not confirm it"),
                );
            } else {
                ctx.host
                    .log(Level::Info, &format!("Finished {action} of {app}"));
            }
        }
        DmStatus::Paused => {}
    }
}
