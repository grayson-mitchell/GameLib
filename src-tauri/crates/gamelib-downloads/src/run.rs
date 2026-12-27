//! Running one queue element (the TS `installQueueElement` and `updateQueueElement`).
//!
//! [`run_element`] does what surrounds a [`Runner`] call: the checks that refuse a run, the status
//! and the start toast, the call itself (an install runs under the stall watchdog, an update does
//! not), and what a run's end owes the renderer and the user. It touches neither the queue nor the
//! store; the actor does that with the [`RunOutcome`] it answers, and `crate::notify` tells the user
//! how the element ended.
//!
//! The runner is handed the element with its `params` already in the form the TS call site built:
//! an install's `path` without `'` and its `sdlList` without empty entries, an update's `unattended`
//! as a boolean. Which of the params a runner passes on is the runner adapter's business.

use gamelib_i18n::Catalog;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::{json, Map};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::element::{self, DmStatus};
use crate::notify::{known_title, shown_title};
use crate::ports::{BoxFuture, Dialog, DialogButton, DownloadsCtx, RunError, RunOutcome};
use crate::watchdog::{with_stall_timeout, Trip, WatchdogEvent, INSTALL_NO_PROGRESS_TIMEOUT};

/// Which of the two sequences a run is: the element's `type`.
pub use crate::element::Kind as RunKind;

/// Runs `element` as a `kind` and answers how it ended.
///
/// `cancel` is this run's own token and goes to the runner. `watchdog_events` carries the run's
/// progress and its waits on the user; only an install reads it, an update has no watchdog (D-06).
/// Nothing here fails: a run that could not start is an outcome with [`DmStatus::Error`].
pub async fn run_element(
    ctx: &DownloadsCtx,
    element: &Json,
    kind: RunKind,
    cancel: CancellationToken,
    watchdog_events: mpsc::Receiver<WatchdogEvent>,
) -> RunOutcome {
    let (Some(app), Some(runner)) = (element::app_name(element), element::runner(element)) else {
        ctx.host.log(
            Level::Error,
            "Can not run a queue element that names no app or no runner",
        );
        return RunOutcome::of(DmStatus::Error);
    };
    let known = known_title(ctx, element, runner, app);
    if known.is_none() {
        ctx.host.log(
            Level::Warning,
            &format!(
                "Neither the library nor the queued download has a title for app {app} of runner {runner}"
            ),
        );
    }
    let run = Run {
        ctx,
        element,
        app,
        runner,
        log_name: known.clone().unwrap_or_else(|| app.to_owned()),
        title: shown_title(ctx, known),
    };
    match kind {
        RunKind::Install => run.install(cancel, watchdog_events).await,
        RunKind::Update => run.update(cancel).await,
    }
}

struct Run<'a> {
    ctx: &'a DownloadsCtx,
    element: &'a Json,
    app: &'a str,
    runner: &'a str,
    /// What the user is shown.
    title: String,
    /// What a log line names the game by: its title, else the app name.
    log_name: String,
}

impl Run<'_> {
    async fn install(
        &self,
        cancel: CancellationToken,
        watchdog_events: mpsc::Receiver<WatchdogEvent>,
    ) -> RunOutcome {
        let ctx = self.ctx;
        if !ctx.host.online() {
            self.log_offline("install");
            return RunOutcome::of(DmStatus::Error);
        }
        if self
            .refused_by_epic_outage(
                "box.warning.epic.install",
                "Epic Servers are having major outage right now, the game cannot be installed!",
            )
            .await
        {
            return RunOutcome::of(DmStatus::Error);
        }
        // A pause or a cancel that came during the checks: there is no abort registered yet that
        // could reach the runner, so it must not be called.
        if cancel.is_cancelled() {
            return RunOutcome::of(DmStatus::Abort);
        }
        // Asked before the first frame, which would replace what the other operation shows.
        if ctx.runner.busy(self.element) {
            return RunOutcome::busy();
        }
        if self.runner == "gog" {
            ctx.host.remove_gog_manifest(self.app);
        }

        let mut status = self.status_payload("installing");
        if let Some(path) = element::install_path(self.element) {
            status["folder"] = json!(path);
        }
        ctx.emitter.game_status(Json::from(status));

        let external = element::is_steam_managed_externally(self.element);
        if !external {
            ctx.host.notify(
                &self.title,
                &(ctx.catalog)().t_unescaped(
                    "notify.install.startInstall",
                    "Installation Started",
                    &Map::new(),
                ),
            );
            let dlcs = element::install_dlcs(self.element).len();
            if dlcs > 0 {
                ctx.host.log(
                    Level::Warning,
                    &format!(
                        "installDlcs ({dlcs} DLC(s)) present for non-Steam runner '{}' — the Steam-focused install path does not fan these out; Epic/GOG DLC install is intentionally out of scope (WR-02/D-11).",
                        self.runner
                    ),
                );
            }
        }

        ctx.host.fetch_known_fixes(self.app, self.runner);

        let prepared = install_element(self.element);
        let mut run = ctx.runner.install(prepared, cancel.clone());
        let log = |level: Level, message: &str| ctx.host.log(level, message);
        let ended = with_stall_timeout(
            self.app,
            &mut run,
            watchdog_events,
            &*ctx.runner,
            self.element,
            &log,
        )
        .await;

        // Each failure has a line for the log and a reason for the dialog. They differ only for a
        // stall: the log line is stable English and the reason is the catalogue's.
        let (outcome, logged, reason) = match ended {
            Ok(outcome) => match &outcome.error {
                Some(error) if outcome.status == DmStatus::Error && error.timed_out => {
                    let failed = failed_with(error.clone());
                    (failed, TIMED_OUT.to_owned(), TIMED_OUT.to_owned())
                }
                error => {
                    let message = error.as_ref().map_or("", |e| e.message.as_str());
                    let (logged, reason) = (message.to_owned(), message.to_owned());
                    (outcome, logged, reason)
                }
            },
            Err(trip) => {
                // The trip is only the watchdog's report: the runner is still unwinding.
                cancel.cancel();
                unwind(ctx, run);
                let failed = failed_with(RunError {
                    message: trip.message(STALL_LABEL),
                    ..RunError::default()
                });
                (
                    failed,
                    stall_log_line(&trip),
                    stall_reason(&(ctx.catalog)()),
                )
            }
        };
        // Refused after the run started. The abort, the Stop, the `done` and the dialog of
        // `finish_install` would all hit the operation that holds the title.
        if outcome.is_busy() {
            return outcome;
        }
        if outcome.status == DmStatus::Error {
            self.log_failure("Installation", &logged);
        }
        self.finish_install(&outcome, &reason, external);
        outcome
    }

    /// The TS `finally` of an install, in its order: the abort, Steam's stop, the status, the dialog.
    fn finish_install(&self, outcome: &RunOutcome, reason: &str, external: bool) {
        let ctx = self.ctx;
        let failed = outcome.status == DmStatus::Error;
        if failed {
            // A failed run's download must not outlive it. A runner that unregistered its own abort
            // before it answered has nothing left to signal, which is not an error.
            if ctx.runner.abortable(self.element) {
                ctx.host.log(
                    Level::Info,
                    &format!(
                        "Aborting in-flight download for {} after terminal install failure",
                        self.app
                    ),
                );
                ctx.runner.abort(self.element);
            } else {
                ctx.host.log(
                    Level::Warning,
                    &format!(
                        "No in-flight download to abort for {} — the install failed outside its abort controller's lifetime",
                        self.app
                    ),
                );
            }
            if external {
                ctx.runner.stop(self.element);
            }
        }

        // A run the store's own client took over gets its terminal status from that client's
        // poller. One that deferred, aborted or failed started no poller, so it is cleared here.
        if !external
            || outcome.deferred_to_setup
            || matches!(outcome.status, DmStatus::Abort | DmStatus::Error)
        {
            ctx.emitter
                .game_status(Json::from(self.status_payload("done")));
        }

        if external && failed {
            let buttons = match outcome.error.as_ref().and_then(|e| e.action.as_deref()) {
                Some("signIn") => vec![DialogButton {
                    text: (ctx.catalog)().t(
                        "gamelib:box.error.install.signInToSteam",
                        "Sign in to Steam",
                        &Map::new(),
                    ),
                    action: Some("steamSignIn".to_owned()),
                }],
                _ => Vec::new(),
            };
            let mut params = Map::new();
            params.insert("title".to_owned(), json!(self.title));
            params.insert(
                "error".to_owned(),
                json!(if reason.is_empty() {
                    "Unknown error"
                } else {
                    reason
                }),
            );
            ctx.host.dialog(Dialog {
                title: (ctx.catalog)().t("box.error.title", "Error", &Map::new()),
                message: (ctx.catalog)().t(
                    "gamelib:box.error.install.failed",
                    "The installation of {{title}} failed: {{error}}",
                    &params,
                ),
                buttons,
            });
        }
    }

    async fn update(&self, cancel: CancellationToken) -> RunOutcome {
        let ctx = self.ctx;
        if !ctx.host.online() {
            self.log_offline("update");
            return RunOutcome::of(DmStatus::Error);
        }
        if self
            .refused_by_epic_outage(
                "box.warning.epic.update",
                "Epic Servers are having major outage right now, the game cannot be updated!",
            )
            .await
        {
            return RunOutcome::of(DmStatus::Error);
        }
        if cancel.is_cancelled() {
            return RunOutcome::of(DmStatus::Abort);
        }
        // Asked before the first frame, which would replace what the other operation shows.
        if ctx.runner.busy(self.element) {
            return RunOutcome::busy();
        }

        ctx.emitter
            .game_status(Json::from(self.status_payload("updating")));
        ctx.host.notify(
            &self.title,
            &(ctx.catalog)().t_unescaped("notify.update.started", "Update Started", &Map::new()),
        );

        let ran = ctx
            .runner
            .update(update_element(self.element), cancel)
            .await;
        let outcome = RunOutcome {
            deferred_to_setup: false,
            handed_off_to_steam: ran.status == DmStatus::Done && ran.handed_off_to_steam,
            ..ran
        };
        // Refused after the run started: no `done` either. The operation that holds the title owns
        // the tile and sends the terminal status.
        if outcome.is_busy() {
            return outcome;
        }
        if outcome.status == DmStatus::Error {
            let message = outcome.error.as_ref().map_or("", |e| e.message.as_str());
            self.log_failure("Update", message);
        }

        // A hand-off stays 'updating' until the update poll sends the terminal status.
        let payload = if outcome.handed_off_to_steam {
            let mut payload = self.status_payload("updating");
            payload["managedBySteam"] = json!(true);
            payload
        } else {
            self.status_payload("done")
        };
        ctx.emitter.game_status(Json::from(payload));
        outcome
    }

    /// Whether this is an Epic run and Epic reports a major outage. The refusal shows its dialog.
    async fn refused_by_epic_outage(&self, key: &str, default: &str) -> bool {
        if self.runner != "legendary" || !self.ctx.host.epic_outage().await {
            return false;
        }
        let catalog = (self.ctx.catalog)();
        self.ctx.host.dialog(Dialog {
            title: catalog.t("box.warning.title", "Warning", &Map::new()),
            message: catalog.t(key, default, &Map::new()),
            buttons: Vec::new(),
        });
        true
    }

    fn status_payload(&self, status: &str) -> serde_json::Value {
        json!({ "appName": self.app, "runner": self.runner, "status": status })
    }

    fn log_offline(&self, what: &str) {
        self.ctx.host.log(
            Level::Warning,
            &format!("App offline, skipping {what} for game '{}'.", self.log_name),
        );
    }

    fn log_failure(&self, action: &str, error: &str) {
        self.ctx.host.log(
            Level::Error,
            &format!("{action} of {} failed with: {error}", self.app),
        );
    }
}

/// The reason of a run whose runner gave up on a request that never answered.
const TIMED_OUT: &str = "install did not settle — connection may be stale";

/// What a stalled run's [`RunError`] is labelled with.
const STALL_LABEL: &str = "installQueueElement install stall watchdog";

/// The reason the user is shown for a stalled install, naming the window in minutes (D-05).
pub fn stall_reason(catalog: &Catalog) -> String {
    let mut params = Map::new();
    params.insert(
        "defaultValue_one".to_owned(),
        json!("No download progress for {{count}} minute — the install was stopped"),
    );
    catalog.t_count(
        "gamelib:box.error.install.stalled",
        "No download progress for {{count}} minutes — the install was stopped",
        window_minutes(),
        &params,
    )
}

fn window_minutes() -> u64 {
    (INSTALL_NO_PROGRESS_TIMEOUT.as_secs() + 30) / 60
}

fn stall_log_line(trip: &Trip) -> String {
    format!(
        "install stalled — no progress observed for {}s (no-progress bound {}m)",
        (trip.since_progress.as_millis() + 500) / 1000,
        window_minutes()
    )
}

/// An error outcome that defers and hands off nothing.
fn failed_with(error: RunError) -> RunOutcome {
    RunOutcome {
        error: Some(error),
        ..RunOutcome::of(DmStatus::Error)
    }
}

/// Lets a run that tripped its watchdog go on to its own end. The element is settled without it, so
/// the next one can start, but the runner still has a download to stop: dropping its future would
/// abandon that half way. It is in-flight work until then, so an exit's drain waits for it (D-15).
fn unwind(ctx: &DownloadsCtx, run: BoxFuture<RunOutcome>) {
    let registrant = ctx.shutdown.register(UNWIND_REGISTRANT);
    tokio::spawn(async move {
        run.await;
        drop(registrant);
    });
}

/// The shutdown registrant a tripped run holds until its runner answers.
pub const UNWIND_REGISTRANT: &str = "downloads-run-unwind";

/// `element` with one `params` key replaced.
fn with_param(element: &mut Json, key: &str, value: Json) {
    let Json::Obj(obj) = element else {
        return;
    };
    if let Some(Json::Obj(params)) = obj.get_mut("params") {
        params.insert_js(key, value);
    }
}

/// The element an install's runner is handed: `path` without `'`, `sdlList` without empty entries.
fn install_element(element: &Json) -> Json {
    let mut prepared = element.clone();
    if let Some(path) = element::install_path(element) {
        with_param(
            &mut prepared,
            "path",
            Json::from(json!(path.replace('\'', ""))),
        );
    }
    let sdl: Vec<&str> = element::sdl_list(element)
        .into_iter()
        .filter(|entry| !entry.is_empty())
        .collect();
    with_param(&mut prepared, "sdlList", Json::from(json!(sdl)));
    prepared
}

/// The element an update's runner is handed: `unattended` is `true` only for a JSON `true`.
fn update_element(element: &Json) -> Json {
    let mut prepared = element.clone();
    let unattended = element::unattended(element);
    with_param(&mut prepared, "unattended", Json::Bool(unattended));
    prepared
}
