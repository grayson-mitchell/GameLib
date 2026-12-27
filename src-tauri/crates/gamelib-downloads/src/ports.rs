//! What the download manager needs from the outside, as traits the shell implements.
//!
//! The crate depends on no runner crate and not on `tauri` (D-12, D-15): an install or an update is
//! a [`Runner`] call, everything else the queue asks of the app is a [`Host`] call, what it tells
//! the renderer goes through an [`Emitter`], and time comes from a [`Clock`]. An element is passed
//! as the [`Json`] it is persisted as; `crate::element` reads it.
//!
//! An async method answers a [`BoxFuture`], so the traits stay object safe and need no
//! `async-trait`. A future owns what it uses: it takes its element by value.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;

use gamelib_log::Level;
use gamelib_store::json::Json;
/// Re-exported so a [`Runner`] implementation names the token from here and needs no `tokio-util` of its own.
pub use tokio_util::sync::CancellationToken;

use gamelib_core::helper_output::FailCause;

use crate::element::DmStatus;
use crate::handle::QueueState;

/// The future an async port method answers.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Why a run failed, as the runner classified it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunError {
    /// The reason text the failure dialog shows.
    pub message: String,
    /// The TS `InstallErrorAction`, when the failure has a specific affordance (`signIn`).
    pub action: Option<String>,
    /// The runner gave up on a request that never answered (the TS `isTimeoutError`). The run
    /// sequence shows its own reason for this instead of `message`.
    pub timed_out: bool,
    /// Another operation holds the title and the run touched nothing, so whatever that operation
    /// shows stays, and the user is told to try again when it finishes.
    pub busy: bool,
    /// Why the run failed, where the store knows. The notification says it.
    pub cause: Option<FailCause>,
}

/// The catalogue in the user's language now. It is asked at each use and never held, so a language
/// changed in Settings reaches the next notice.
pub type CatalogSource = Arc<dyn Fn() -> Arc<Catalog> + Send + Sync>;

/// What one run is run with: the ports, the catalogue its copy comes from and the shutdown it
/// registers in-flight work with (D-15). Production passes `gamelib_core::shutdown::global().clone()`,
/// a test its own `Shutdown::new()`.
#[derive(Clone)]
pub struct DownloadsCtx {
    pub runner: Arc<dyn Runner>,
    pub host: Arc<dyn Host>,
    pub emitter: Arc<dyn Emitter>,
    pub clock: Arc<dyn Clock>,
    pub catalog: CatalogSource,
    pub shutdown: Shutdown,
}

/// How one install or update run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    pub status: DmStatus,
    /// A guided setup was deferred and nothing was installed, so the run is not recorded as finished.
    pub deferred_to_setup: bool,
    /// The store's own client took the download over; its poller owns the terminal status.
    pub handed_off_to_steam: bool,
    pub error: Option<RunError>,
    /// The runner answered without saying how the run ended (the TS `status: undefined`). `status`
    /// then means nothing: nothing is said about the end, and history records no status for a new
    /// entry and `abort` for one it replaces.
    pub unreported: bool,
    /// The run ended as done and the store could not confirm it. The notification says so and the history keeps the mark.
    pub unconfirmed: bool,
}

impl RunOutcome {
    /// An outcome that is `status` and nothing else.
    pub fn of(status: DmStatus) -> RunOutcome {
        RunOutcome {
            status,
            deferred_to_setup: false,
            handed_off_to_steam: false,
            error: None,
            unreported: false,
            unconfirmed: false,
        }
    }

    /// The refusal of a run whose title another operation holds: an error with [`RunError::busy`].
    pub fn busy() -> RunOutcome {
        RunOutcome {
            error: Some(RunError {
                busy: true,
                ..RunError::default()
            }),
            ..RunOutcome::of(DmStatus::Error)
        }
    }

    /// Whether the run was refused because another operation holds the title.
    pub fn is_busy(&self) -> bool {
        self.status == DmStatus::Error && self.error.as_ref().is_some_and(|error| error.busy)
    }

    /// An answer that carries no status.
    pub fn unreported() -> RunOutcome {
        RunOutcome {
            unreported: true,
            ..RunOutcome::of(DmStatus::Done)
        }
    }
}

/// The store runners, behind one seam. The implementation picks the runner from the element's
/// `params.runner`.
pub trait Runner: Send + Sync {
    /// Installs `element`. `cancel` is this run's own token: it fires for this run and no other.
    fn install(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome>;

    /// Updates `element`, with the same token contract as [`Runner::install`].
    fn update(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome>;

    /// Whether another operation holds the element's title, so that a run of it now would be
    /// refused. A run of the same title that this one would join is not one.
    fn busy(&self, element: &Json) -> bool;

    /// Whether an abort is registered for the element's app (the TS `aborts.has`). The stall
    /// watchdog asks before it signals one, so a trip with nothing to signal says so.
    fn abortable(&self, element: &Json) -> bool;

    /// Signals the abort registered for the element's app (the TS abort registry). `true` when
    /// there was one to signal.
    fn abort(&self, element: &Json) -> bool;

    /// Stops the element's game operation (the TS `game.stop(false)`). Never waits for the run to
    /// unwind.
    fn stop(&self, element: &Json);
}

/// What deleting a cancelled download's files came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelDelete {
    /// The files are gone, or there was nothing to delete. No notice is shown.
    Done,
    /// The download was removed and its folder kept, because another game uses it.
    KeptSharedDirectory,
    /// The delete was refused, or could not be asked for. Some or all of the files may remain.
    Refused,
    /// The delete was refused because there was nothing of the cancelled download to delete: no
    /// partial install was recorded, the title was already installed (an update, which is kept), or
    /// a new install has started. No files were left behind, so no notice is shown.
    NothingToDelete,
}

/// One button of a [`Dialog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogButton {
    pub text: String,
    /// The serialisable action the renderer maps to a handler (`steamSignIn`), if any.
    pub action: Option<String>,
}

/// An error dialog for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    pub title: String,
    pub message: String,
    /// Empty means the renderer's default buttons.
    pub buttons: Vec<DialogButton>,
}

/// Everything the queue asks of the app around a run.
pub trait Host: Send + Sync {
    /// Whether the connectivity monitor says the app is online.
    fn online(&self) -> bool;

    /// Whether Epic reports a major outage.
    fn epic_outage(&self) -> BoxFuture<bool>;

    /// Starts the known-fixes fetch for a game. Fire and forget: a failure is the host's to log.
    fn fetch_known_fixes(&self, app_name: &str, runner: &str);

    /// Deletes a stale gogdl manifest for `app_name`, which would otherwise end an install as soon
    /// as it starts. A missing manifest is not an error.
    fn remove_gog_manifest(&self, app_name: &str);

    /// The `params.size` text for an element that is about to be enqueued (`?? MB` when unknown).
    fn size_text(&self, element: Json) -> BoxFuture<Result<String, String>>;

    /// The GOG redistributables element to queue ahead of `element`, with its dependencies set, or
    /// `None` when `element` needs none.
    fn gog_redist_element(&self, element: Json) -> BoxFuture<Result<Option<Json>, String>>;

    /// Whether the Steam install `element` asks for is already a current full install. Anything
    /// but a definite yes is `false`.
    fn steam_head_installed(&self, element: Json) -> BoxFuture<bool>;

    /// Deletes what a cancelled download left on disk, through the runner's safety check.
    fn cancel_delete(&self, element: Json) -> BoxFuture<CancelDelete>;

    /// The game's title from the live library, or `None` when the library has none. The caller
    /// picks the fallback.
    fn game_title(&self, runner: &str, app_name: &str) -> Option<String>;

    /// Shows a notification.
    fn notify(&self, title: &str, body: &str);

    /// Shows an error dialog.
    fn dialog(&self, dialog: Dialog);

    /// Writes one line to the app log, under the download manager's prefix.
    fn log(&self, level: Level, message: &str);
}

/// What the queue tells the renderer and the app's event listeners.
pub trait Emitter: Send + Sync {
    /// The queue, the finished history or the state changed.
    fn queue_changed(&self, elements: &[Json], finished: &[Json], state: QueueState);

    /// A `gameStatusUpdate`, with the TS `GameStatus` object as `payload`.
    fn game_status(&self, payload: Json);
}

/// The wall clock an element's timestamps come from.
pub trait Clock: Send + Sync {
    /// Milliseconds since the Unix epoch (the TS `Date.now()`).
    fn now_ms(&self) -> u64;
}

#[cfg(test)]
mod tests {
    use super::*;

    // The traits are held as `Arc<dyn _>` by the actor: a change that loses object safety or
    // `Send + Sync` fails here, not in the plan that first stores one.
    #[test]
    fn the_ports_are_object_safe_and_shareable() {
        fn shareable<T: ?Sized + Send + Sync>() {}
        shareable::<dyn Runner>();
        shareable::<dyn Host>();
        shareable::<dyn Emitter>();
        shareable::<dyn Clock>();
    }

    #[test]
    fn a_plain_outcome_defers_and_hands_off_nothing() {
        let outcome = RunOutcome::of(DmStatus::Done);
        assert_eq!(outcome.status, DmStatus::Done);
        assert!(!outcome.deferred_to_setup);
        assert!(!outcome.handed_off_to_steam);
        assert_eq!(outcome.error, None);
    }
}
