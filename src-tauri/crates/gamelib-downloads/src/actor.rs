//! The download queue (the TS `downloadqueue.ts`), as one actor task.
//!
//! [`spawn_actor`] starts the task and answers the [`DownloadsHandle`] the shell holds. The task owns
//! the queue, the finished history, the queue state, the current element and the pause flags, and is
//! the only writer of the `store/download-manager` row. Every change is persisted first, emitted
//! second and published on the snapshot channel last; a change that could not be persisted is not
//! emitted.
//!
//! The loop never waits for a run. A run, a size lookup and the check of a Steam head are spawned
//! off it and report back on an internal completion channel, so a pause or a cancel is handled while
//! any of them is in flight. The TS `initQueue` loop is therefore split at its awaits: `advance` is
//! the top of the loop, `head_checked` continues after the Steam check and `settled` after the run.
//! What a pass of `advance` was made for travels with the wait for the Steam check.
//!
//! It does what the TS did on every recorded scenario, except where the case's entry in
//! `tests/fixtures/golden/queue/deltas.json` says it fixes a TS defect (D-11).
//!
//! The first element is the current one. What starts next is the first element that may start, and
//! it moves to the front when it does. An element may not start while the user's pause is on it,
//! while it is deferred, or while it is a Windows GOG game whose redistributables are queued ahead of
//! it and paused. So a pause, a cancel or a removal of the current download starts the next one, and
//! a download resumed by name waits its turn without interrupting the one that is running.
//!
//! A pause the user pressed is persisted as `userPaused` on the element it was pressed on (D-01) and
//! stays on it until the user resumes that element. A pause made for any other reason, a lost
//! connection or a quit, is not persisted (D-02).
//!
//! A Steam download an earlier session left behind is deferred: nothing starts it until the user
//! resumes it or asks for the title again (D-03). The startup resume stops at the first one and
//! offers it. Every later pass skips it, and marks it `userPaused` when something behind it starts.
//!
//! A lost connection holds the whole queue, and so does a start that finds the app offline. Coming
//! online lifts that hold and nothing else. The one exception is a download queued offline into an
//! empty queue: it fails at once, while the user is still looking at it.
//!
//! A quit is the handle's quitting flag, not a command: a run the exit ends may settle before
//! [`Command::MarkQuitting`] is received, and a full channel drops that command altogether. Once the
//! flag is set no run is started and no settle finishes, records or removes anything, so the head
//! is still queued for the next process to resume. The one exception is the history of a cancelled
//! run: its entry has left the queue already, so its end still records it.
//!
//! An app has one run at a time. A resume that arrives before the run a pause aborted has settled
//! queues its start behind that run, and every start, queued or not, takes the next generation
//! number. A settle whose generation is older than its app's latest is superseded: it starts the
//! queued run and records nothing. A pause, a cancel, a stall trip and a quit take no generation, so
//! the settle of the run they end is processed like any other.
//!
//! A cancel takes its entry out of the queue at once. If the same title is queued again before the
//! cancelled run has ended, the entry in the queue is the new request's: that run's settle records
//! the history and moves the queue on, and neither removes the entry nor says it is done. An entry a
//! cancel could not remove does not start while that run unwinds, unless it is asked for again.
//! The history entry of a cancelled download is written at the end of its run, or by the cancel
//! itself when no run is left to write it. A download that never started has none.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::Poll;

use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::{json, Map};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

use crate::element::{self, DmStatus, Kind};
use crate::finished;
use crate::handle::{ActorEnds, Command, DownloadsHandle, QueueSnapshot, QueueState};
use crate::notify::{known_title, process_notification, shown_title};
use crate::ports::{CancelDelete, DownloadsCtx, RunError, RunOutcome};
use crate::run::run_element;
use crate::store::DownloadStore;
use crate::watchdog::WatchdogEvent;

/// How many commands may wait for the loop before a sender waits for room (T-93-21). The loop never
/// waits for a run, so it drains them between store writes; progress updates stop at three quarters
/// ([`DownloadsHandle::try_send_progress`]), and the rest is for commands that must not be dropped.
const COMMAND_CAPACITY: usize = 1024;

/// How many watchdog events a run may have unread. A run reads them as they come; one that falls
/// this far behind loses events, with a log line.
const WATCHDOG_EVENT_CAPACITY: usize = 1024;

/// Starts the download queue over `store` and answers its handle.
///
/// The persisted queue and history are read before this returns, so the handle's first snapshot
/// already holds them, and the persisted head is the current element: a pause or a cancel reaches it
/// before anything has run. `startup_state` is the state until the first command (production passes
/// [`QueueState::Idle`]). Nothing is started until a command asks for it.
///
/// Call it on a tokio runtime. The task ends when every clone of the handle is gone.
pub fn spawn_actor(
    ctx: DownloadsCtx,
    store: DownloadStore,
    startup_state: QueueState,
) -> DownloadsHandle {
    let (queue, finished) = store.load();
    let history = store.clone();
    let deferred = queue
        .iter()
        .filter(|element| element::is_steam_managed_externally(element))
        .cloned()
        .collect();
    // A head the user paused stays paused over a restart (D-01).
    let startup_state = if queue.first().is_some_and(element::user_paused) {
        QueueState::Paused
    } else {
        startup_state
    };
    let (handle, ends) = DownloadsHandle::channel(
        COMMAND_CAPACITY,
        QueueSnapshot {
            elements: queue.clone(),
            finished,
            state: startup_state,
        },
    );
    let handle = handle.reading_history_from(history);
    let ActorEnds {
        commands,
        snapshots,
        quitting,
    } = ends;
    let (reports, reports_rx) = mpsc::unbounded_channel();
    let actor = Actor {
        ctx,
        store,
        current: queue.first().cloned(),
        boot_queue: queue.clone(),
        queue,
        state: startup_state,
        held_offline: false,
        deferred,
        started_up: false,
        resumed: false,
        quitting,
        snapshots,
        reports,
        runs: Vec::new(),
        next_run: 0,
        generation: 0,
        latest: HashMap::new(),
        queued: HashMap::new(),
    };
    tokio::spawn(actor.serve(commands, reports_rx));
    handle
}

/// What work spawned off the loop reports back.
enum Report {
    /// The size lookup for a new element ended. `redist` is what has to be queued ahead of it.
    Sized {
        element: Json,
        size: Result<String, String>,
        redist: Option<Result<Option<Json>, String>>,
    },
    /// The host said whether the Steam install at the head is already installed.
    HeadChecked {
        pass: Pass,
        element: Json,
        installed: bool,
    },
    /// Run `run` ended.
    RunSettled { run: u64, outcome: RunOutcome },
}

/// What the redistributables lookup for a new element came to.
enum Redist {
    /// Nothing was looked up: the title is already queued.
    NotLooked,
    /// The lookup failed, so what the element needs is not known.
    Failed,
    /// The element needs none.
    NotNeeded,
    /// What has to be queued ahead of the element.
    Needed(Json),
}

/// What a pass of [`Actor::advance`] is made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// The pass [`Command::Startup`] makes: it offers a deferred download and goes no further.
    Startup,
    /// The pass for a new element that is the only one queued: offline, its run is started and
    /// fails, so the user is told at once.
    Alone,
    /// Every other pass.
    Next,
}

/// Why a run was stopped. A cancel overrides a pause, and a pause never overrides a cancel, which is
/// the order of the variants. A quit counts as a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stop {
    Paused,
    Cancelled,
}

/// One run that has been started and has not reported back: its app's in-flight marker.
struct InFlight {
    id: u64,
    /// The generation it was started as.
    generation: u64,
    /// Why it was stopped, if it was. A stopped run is only unwinding, so its app's next run may be
    /// queued behind it.
    stop: Option<Stop>,
    /// What was asked for, when the download was queued again after the cancel that stopped this
    /// run.
    requeued: Option<Json>,
    /// The element as it was when the run started, with its `startTime`.
    element: Json,
    cancel: CancellationToken,
    events: mpsc::Sender<WatchdogEvent>,
}

/// A start waiting for the aborted run of the same app to settle.
struct QueuedStart {
    /// The head as it was stamped and published when the start was queued.
    element: Json,
}

struct Actor {
    ctx: DownloadsCtx,
    store: DownloadStore,
    queue: Vec<Json>,
    state: QueueState,
    /// The whole queue waits for the connection. Nothing is started while it holds, and coming
    /// online lifts it. It is never persisted.
    held_offline: bool,
    /// The element a pause stops: the persisted head at boot, then whatever was last started,
    /// deferred or held at the head. It is cleared when its download leaves the queue. A cancel may
    /// delete its files, as it may those of any element that has started.
    current: Option<Json>,
    /// The persisted Steam downloads of the boot queue that the user has not asked for yet (D-03).
    /// One leaves when it is resumed, when it is queued again by hand and when it leaves the queue.
    deferred: Vec<Json>,
    /// The first [`Command::Startup`] has been handled, so the prune has run.
    started_up: bool,
    /// The queue this process booted with: what an earlier one left behind. Until
    /// [`Command::Startup`] these are the startup resume's to start, or a resume's.
    boot_queue: Vec<Json>,
    /// A resume has been handled, so the persisted downloads were asked for.
    resumed: bool,
    /// The handle's quitting flag, set synchronously by whoever marks the quit (D-02).
    quitting: Arc<AtomicBool>,
    snapshots: watch::Sender<QueueSnapshot>,
    reports: mpsc::UnboundedSender<Report>,
    runs: Vec<InFlight>,
    next_run: u64,
    /// The last generation handed out.
    generation: u64,
    /// Per app, the generation of the latest run started or queued.
    latest: HashMap<String, u64>,
    /// Per app, the start waiting for that app's aborted run to settle.
    queued: HashMap<String, QueuedStart>,
}

impl Actor {
    async fn serve(
        mut self,
        mut commands: mpsc::Receiver<Command>,
        mut reports: mpsc::UnboundedReceiver<Report>,
    ) {
        loop {
            tokio::select! {
                biased;
                // Never `None`: the actor holds a sender itself.
                Some(report) = reports.recv() => self.on_report(report).await,
                command = commands.recv() => match command {
                    Some(command) => self.on_command(command).await,
                    None => return,
                },
            }
        }
    }

    async fn on_command(&mut self, command: Command) {
        match command {
            Command::Enqueue { element } => self.enqueue(element).await,
            Command::Remove { app_name } => self.remove(&app_name).await,
            Command::Pause => {
                // With a run in flight, its end moves the queue on.
                if self.pause(true) && self.runs.is_empty() {
                    self.advance(Pass::Next).await;
                }
            }
            Command::Resume => self.resume().await,
            Command::ResumeEntry { app_name, runner } => {
                self.resume_entry(&app_name, &runner).await;
            }
            Command::Cancel {
                app_name,
                runner,
                remove_downloaded,
            } => self.cancel(&app_name, &runner, remove_downloaded).await,
            Command::Startup => {
                // Ahead of anything that looks at the state or the head, so no gate on starting a
                // run can skip it (D-13).
                if !self.started_up {
                    self.started_up = true;
                    let held = self.head_is_user_paused();
                    self.prune_unknown_runners();
                    // The pause was the pruned head's, so nothing is left to hold the queue.
                    if held && !self.head_is_user_paused() {
                        self.state = QueueState::Idle;
                        self.publish();
                    }
                }
                // A running queue is left alone: an enqueue may have started it already. A paused
                // download holds only itself back (D-04, D-08).
                if self.state != QueueState::Running {
                    self.advance(Pass::Startup).await;
                }
            }
            Command::Online(online) => self.connectivity(online).await,
            Command::Progress { app, payload } => {
                self.forward(WatchdogEvent::Progress {
                    app_name: app,
                    status: payload.to_value(),
                });
            }
            Command::AwaitingUser { app, value } => {
                self.forward(WatchdogEvent::AwaitingUser {
                    app_name: app,
                    awaiting: value,
                });
            }
            // The fact is the shared flag; the command is only a wake-up.
            Command::MarkQuitting => self.abort_for_quit(),
            // A handed-off bridge run settles inside its runner call, so nothing sends this.
            Command::BridgeSettled { .. } => {}
        }
    }

    async fn on_report(&mut self, report: Report) {
        match report {
            Report::Sized {
                element,
                size,
                redist,
            } => self.sized(element, size, redist).await,
            Report::HeadChecked {
                pass,
                element,
                installed,
            } => self.head_checked(pass, element, installed).await,
            Report::RunSettled { run, outcome } => self.settled(run, outcome).await,
        }
    }

    fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }

    /// Whether `element` is for a download this process booted with.
    fn is_persisted(&self, element: &Json) -> bool {
        let mut booted = self.boot_queue.iter();
        booted.any(|boot| element::same_entry(boot, element))
    }

    fn head_is_user_paused(&self) -> bool {
        self.queue.first().is_some_and(element::user_paused)
    }

    fn is_deferred(&self, element: &Json) -> bool {
        let mut deferred = self.deferred.iter();
        deferred.any(|entry| element::same_entry(entry, element))
    }

    fn end_deferral(&mut self, element: &Json) {
        self.deferred
            .retain(|entry| !element::same_entry(entry, element));
    }

    fn is_current(&self, element: &Json) -> bool {
        let current = self.current.as_ref();
        current.is_some_and(|current| element::same_entry(current, element))
    }

    /// Whether `element` is queued only because its cancel could not be saved: the cancelled run is
    /// still unwinding, and the download has not been asked for since.
    fn is_left_by_a_cancel(&self, element: &Json) -> bool {
        self.runs.iter().any(|run| {
            run.stop == Some(Stop::Cancelled)
                && run.requeued.is_none()
                && element::same_entry(&run.element, element)
        })
    }

    /// Whether the queued element at `index` may start: the user's pause is not on it, no cancel has
    /// left it behind, and it is not a game whose redistributables are paused ahead of it.
    fn may_start(&self, index: usize) -> bool {
        let entry = &self.queue[index];
        !element::user_paused(entry)
            && !self.is_left_by_a_cancel(entry)
            && !(needs_redist(entry)
                && self.queue[..index]
                    .iter()
                    .any(|ahead| is_redist(ahead) && element::user_paused(ahead)))
    }

    /// Takes `queue` as the queue, and forgets the deferral of what has left it.
    fn take_queue(&mut self, queue: Vec<Json>) {
        self.deferred
            .retain(|entry| queue.iter().any(|e| element::same_entry(e, entry)));
        self.queue = queue;
    }

    fn log(&self, level: Level, message: &str) {
        self.ctx.host.log(level, message);
    }

    fn publish(&self) {
        self.snapshots.send_replace(QueueSnapshot {
            elements: self.queue.clone(),
            finished: self.store.finished(),
            state: self.state,
        });
    }

    fn emit(&self) {
        self.ctx
            .emitter
            .queue_changed(&self.queue, &self.store.finished(), self.state);
    }

    /// Persists `queue` and takes it as the queue. `false`, with the queue unchanged, when the write
    /// failed: the caller then emits nothing.
    fn save_queue(&mut self, queue: Vec<Json>) -> bool {
        if let Err(error) = self.store.save_queue(&queue) {
            self.log(
                Level::Error,
                &format!("Could not save the download queue: {error}"),
            );
            return false;
        }
        self.take_queue(queue);
        true
    }

    /// [`Actor::save_queue`], as the remove and set a removal is written as.
    fn save_queue_after_removal(&mut self, queue: Vec<Json>) -> bool {
        if let Err(error) = self.store.clear_then_save_queue(&queue) {
            self.log(
                Level::Error,
                &format!("Could not save the download queue: {error}"),
            );
            return false;
        }
        self.take_queue(queue);
        true
    }

    fn prune_unknown_runners(&mut self) {
        let mut queue = self.queue.clone();
        let mut history = self.store.finished();
        let pruned = finished::prune_unknown_runners(&mut queue, &mut history);
        if !pruned.queue.is_empty() {
            self.save_queue(queue);
        }
        if !pruned.finished.is_empty() {
            if let Err(error) = self.store.save_finished(&history) {
                self.log(
                    Level::Error,
                    &format!("Could not save the finished downloads: {error}"),
                );
            }
        }
        if let Some(warning) = pruned.warning() {
            self.log(Level::Warning, &warning);
            self.publish();
        }
    }

    async fn enqueue(&mut self, element: Json) {
        let (Some(_), Some(runner)) = (element::app_name(&element), element::runner(&element))
        else {
            self.log(Level::Error, "Can not add undefined element to queue!");
            return;
        };
        let is_gog = runner == "gog";
        // Ahead of the lookup: the cancelled run may end while it is still out.
        self.queued_again(&element);
        self.send_queued(&element);

        if self.queue.iter().any(|e| element::same_entry(e, &element)) {
            self.add(element, Redist::NotLooked).await;
            return;
        }
        let host = self.ctx.host.clone();
        let reports = self.reports.clone();
        let exiting = self.ctx.shutdown.token();
        tokio::spawn(async move {
            let lookups = async {
                let size = host.size_text(element.clone()).await;
                let redist = if is_gog {
                    Some(host.gog_redist_element(element.clone()).await)
                } else {
                    None
                };
                (size, redist)
            };
            tokio::select! {
                () = exiting.cancelled() => {}
                (size, redist) = lookups => {
                    let _ = reports.send(Report::Sized { element, size, redist });
                }
            }
        });
    }

    /// The `queued` status of an element that waits for its turn. Not while another operation holds
    /// the title: the frame would replace that operation's tile, and a busy run sends no `done` to
    /// take `queued` down again. The element is still queued and still runs its turn.
    fn send_queued(&self, element: &Json) {
        if self.ctx.runner.busy(element) {
            return;
        }
        let (Some(app), Some(runner)) = (element::app_name(element), element::runner(element))
        else {
            return;
        };
        let mut status = json!({ "appName": app, "runner": runner, "status": "queued" });
        if let Some(path) = element::install_path(element) {
            status["folder"] = json!(path);
        }
        self.ctx.emitter.game_status(Json::from(status));
    }

    /// `redist` is `None` for an element whose runner has no redistributables to look up.
    async fn sized(
        &mut self,
        mut element: Json,
        size: Result<String, String>,
        redist: Option<Result<Option<Json>, String>>,
    ) {
        let size = size.unwrap_or_else(|error| {
            self.log(
                Level::Warning,
                &format!("Could not read the download size: {error}"),
            );
            "?? MB".to_owned()
        });
        element::set_size(&mut element, &size);
        let redist = match redist {
            None => Redist::NotLooked,
            Some(Ok(None)) => Redist::NotNeeded,
            Some(Ok(Some(redist))) => Redist::Needed(redist),
            Some(Err(error)) => {
                self.log(
                    Level::Warning,
                    &format!("Could not queue the GOG redistributables: {error}"),
                );
                Redist::Failed
            }
        };
        self.add(element, redist).await;
    }

    /// Puts `element` in the queue, in place of the entry for the same app and runner or at the end
    /// behind `redist`, and starts the queue when nothing is running. The queue is read here, after
    /// any lookup, so what changed during the lookup is kept. The redistributables are queued once:
    /// what another game needs of them is added to the entry that is there.
    async fn add(&mut self, mut element: Json, redist: Redist) {
        // Only the queue marks an element, whatever the caller sent.
        element::strip_user_paused(&mut element);
        element::strip_needs_no_redist(&mut element);
        element::strip_unconfirmed(&mut element);
        let title = element::game_info_title(&element)
            .or_else(|| element::app_name(&element))
            .unwrap_or_default()
            .to_owned();
        let mut queue = self.queue.clone();
        let mut pass = Pass::Next;
        // Asking for a deferred title by hand is asking for it to run.
        let mut asked_for = false;
        // What this element needs queued ahead of it, which asks for that entry too.
        let mut needed = None;
        match queue.iter().position(|e| element::same_entry(e, &element)) {
            Some(index) => {
                let replaced = &queue[index];
                asked_for = self.is_deferred(replaced) && !element::unattended(&element);
                // Queueing a paused download again does not resume it.
                if element::user_paused(replaced) && !asked_for {
                    element::set_user_paused(&mut element);
                }
                if element::needs_no_redist(replaced) {
                    element::set_needs_no_redist(&mut element);
                }
                // What it has downloaded is still its own to delete.
                if let Some(started) = element::start_time(replaced) {
                    element::set_start_time(&mut element, started);
                }
                if is_redist(&element) {
                    add_dependencies(&mut element, replaced);
                }
                queue[index] = element.clone();
            }
            None => {
                if queue.is_empty() {
                    pass = Pass::Alone;
                }
                match redist {
                    Redist::Needed(redist) => {
                        pass = Pass::Next;
                        needed = Some(redist.clone());
                        match queue.iter_mut().find(|e| is_redist(e)) {
                            Some(queued) => add_dependencies(queued, &redist),
                            None => queue.push(redist),
                        }
                    }
                    Redist::NotNeeded if queue.iter().any(is_redist) => {
                        element::set_needs_no_redist(&mut element);
                    }
                    Redist::NotNeeded | Redist::NotLooked | Redist::Failed => {}
                }
                queue.push(element.clone());
            }
        }
        if !self.save_queue(queue) {
            return;
        }
        if asked_for {
            self.end_deferral(&element);
        }
        if let Some(redist) = needed {
            self.queued_again(&redist);
        }
        self.log(
            Level::Info,
            &format!("{title}  was added to the download queue."),
        );
        self.emit();
        self.publish();
        if self.state != QueueState::Running || self.current.is_none() {
            self.advance(pass).await;
        }
    }

    /// The renderer's remove command, which names no runner. A download that is running, or still
    /// unwinding, is stopped as a cancel that keeps its files stops it.
    async fn remove(&mut self, app: &str) {
        let index = self
            .queue
            .iter()
            .position(|e| element::app_name(e) == Some(app));
        let Some(index) = index else {
            self.remove_from_queue(app, None, false);
            return;
        };
        let entry = self.queue[index].clone();
        let in_flight = self
            .runs
            .iter()
            .any(|run| element::same_entry(&run.element, &entry))
            || self
                .queued
                .get(app)
                .is_some_and(|queued| element::same_entry(&queued.element, &entry));
        if in_flight {
            if let Some(runner) = element::runner(&entry) {
                return self.cancel(app, runner, false).await;
            }
        }
        if !self.remove_from_queue(app, None, false) {
            return;
        }
        if self.is_current(&entry) {
            self.current = None;
        }
        self.record_cancelled(entry.clone());
        self.advance_after_removal(index, &entry).await;
    }

    /// Moves the queue on after `removed` has left it from `index`, when nothing is in flight to do
    /// so at its end. The head leaves its place to the next one, and the redistributables may have
    /// held games behind them. What may not start still does not: see [`Actor::advance`].
    async fn advance_after_removal(&mut self, index: usize, removed: &Json) {
        if (index == 0 || is_redist(removed)) && self.runs.is_empty() {
            self.advance(Pass::Next).await;
        }
    }

    /// Takes the first element for `app` out of the queue (the TS `removeFromQueue`). A completed
    /// Steam element gets its `done` from Steam's own poller, so only `force_status` sends one.
    /// `false` when the queue could not be saved.
    /// Removes `app`'s element from the queue. A queue entry is an app name and a runner, so every
    /// caller that knows the runner names it; only the renderer's remove command does not.
    fn remove_from_queue(&mut self, app: &str, runner: Option<&str>, force_status: bool) -> bool {
        if app.is_empty() || !self.store.has_queue() {
            return true;
        }
        let index = self.queue.iter().position(|e| {
            element::app_name(e) == Some(app)
                && (runner.is_none()
                    || runner.is_some_and(|runner| element::runner(e) == Some(runner)))
        });
        if index.is_none() && self.queue.iter().any(|e| element::app_name(e) == Some(app)) {
            // What is queued under this name is another store's download. It stays, and a status
            // names no runner, so none is sent.
            return true;
        }
        let mut external = false;
        if let Some(index) = index {
            external = element::is_steam_managed_externally(&self.queue[index]);
            let mut queue = self.queue.clone();
            let gone = queue.remove(index);
            if !self.save_queue_after_removal(queue) {
                return false;
            }
            // A request for it that a cancelled run was to leave alone has gone with it.
            for run in &mut self.runs {
                if element::same_entry(&run.element, &gone) {
                    run.requeued = None;
                }
            }
        }
        if !external || force_status {
            self.ctx
                .emitter
                .game_status(Json::from(json!({ "appName": app, "status": "done" })));
        }
        self.log(
            Level::Info,
            &format!("{app} removed from download manager."),
        );
        self.emit();
        self.publish();
        true
    }

    fn add_to_finished(&mut self, mut element: Json, status: Option<DmStatus>, unconfirmed: bool) {
        // History is not paused, and the marks are the queue's.
        element::strip_user_paused(&mut element);
        element::strip_needs_no_redist(&mut element);
        // Only this run's own answer says it could not be confirmed.
        element::strip_unconfirmed(&mut element);
        if unconfirmed {
            element::set_unconfirmed(&mut element);
        }
        let app = element::app_name(&element).unwrap_or_default().to_owned();
        // Read now: the renderer clears the history by writing this same row.
        let mut history = self.store.finished();
        finished::upsert_finished(&mut history, element, status);
        if let Err(error) = self.store.save_finished(&history) {
            self.log(
                Level::Error,
                &format!("Could not save the finished downloads: {error}"),
            );
            return;
        }
        self.log(
            Level::Info,
            &format!("{app} added to download manager finished."),
        );
        self.publish();
    }

    /// Records `entry`, which a cancel has taken out of the queue, when no run will: it had started,
    /// and its run was paused and has settled, was superseded, or was of an earlier session. The
    /// GOG redistributables are not recorded.
    fn record_cancelled(&mut self, mut entry: Json) {
        if is_redist(&entry)
            || element::start_time(&entry).is_none()
            || self.a_run_will_record(&entry)
        {
            return;
        }
        element::set_end_time(&mut entry, self.ctx.clock.now_ms());
        self.add_to_finished(entry, Some(DmStatus::Abort), false);
        self.emit();
    }

    /// Whether the end of a run in flight will write the history of `entry`. A run that is merely
    /// paused records nothing when it ends, and neither does a superseded one.
    fn a_run_will_record(&self, entry: &Json) -> bool {
        let app = element::app_name(entry).unwrap_or_default();
        self.runs.iter().any(|run| {
            element::same_entry(&run.element, entry)
                && run.stop != Some(Stop::Paused)
                && !self.is_superseded(app, run.generation)
        })
    }

    /// Whether a later start of `app` has superseded its run of `generation`.
    fn is_superseded(&self, app: &str, generation: u64) -> bool {
        let latest = self.latest.get(app);
        latest.is_some_and(|latest| generation < *latest)
    }

    /// The end of a loop: the queue is idle unless it was paused. Nothing is emitted for it.
    fn end_loop(&mut self) {
        if self.state != QueueState::Paused {
            self.state = QueueState::Idle;
        }
        self.publish();
    }

    /// Whether `head`'s app is already being downloaded or about to be: a run of it that was not
    /// aborted is in flight, or a start of it is queued. Starting it again would install it twice
    /// and supersede the run that is doing the work.
    fn is_live(&self, head: &Json) -> bool {
        let app = element::app_name(head);
        app.is_some_and(|app| self.queued.contains_key(app))
            || self
                .runs
                .iter()
                .any(|run| run.stop.is_none() && element::app_name(&run.element) == app)
    }

    /// The top of the TS `initQueue` loop: finds the first element that may start, moves it to the
    /// front and does what it asks for, up to the next thing that has to be waited for. Nothing
    /// changes for an element that is already live: its own settle moves the queue on.
    async fn advance(&mut self, pass: Pass) {
        loop {
            // A quit or an exit starts nothing new. What is queued stays queued.
            if self.is_quitting() || self.ctx.shutdown.token().is_cancelled() {
                return self.end_loop();
            }
            if self.queue.is_empty() {
                // Nothing is left to hold.
                self.held_offline = false;
                self.current = None;
                if self.state != QueueState::Paused {
                    return self.end_loop();
                }
                self.state = QueueState::Idle;
                self.emit();
                return self.publish();
            }
            if self.held_offline {
                self.current = self.queue.first().cloned();
                self.state = QueueState::Paused;
                return self.publish();
            }
            let Some(index) = (0..self.queue.len()).find(|&i| self.may_start(i)) else {
                self.current = self.queue.first().cloned();
                if self.state != QueueState::Paused {
                    self.state = QueueState::Paused;
                    self.emit();
                }
                return self.publish();
            };
            let found = self.queue[index].clone();
            if is_malformed(&found) {
                // It could be neither run nor removed by name, and would be in the way for ever.
                self.log(
                    Level::Error,
                    "Dropped a queued download element that names no app or no runner",
                );
                let mut queue = self.queue.clone();
                queue.remove(index);
                if !self.save_queue_after_removal(queue) {
                    return self.end_loop();
                }
                self.emit();
                self.publish();
                continue;
            }
            // A persisted download waits for the startup resume, which prunes the queue first and
            // defers a Steam one (D-03). An enqueue, or the end of a run, is not that resume.
            if !self.started_up && !self.resumed && self.is_persisted(&found) {
                return self.end_loop();
            }
            let mut queue = self.queue.clone();
            let mut chosen = index;
            if pass != Pass::Startup && self.is_deferred(&found) {
                let later = (index + 1..queue.len()).find(|&i| {
                    self.may_start(i) && !self.is_deferred(&queue[i]) && !is_malformed(&queue[i])
                });
                if let Some(later) = later {
                    // Passed over, so it shows as paused, with a Resume button of its own, and
                    // still waits after a restart.
                    for passed in &mut queue[index..later] {
                        if self.is_deferred(passed) {
                            element::set_user_paused(passed);
                        }
                    }
                    chosen = later;
                }
            }
            let entry = queue.remove(chosen);
            queue.insert(0, entry.clone());
            let changed = queue != self.queue;
            if changed && !self.save_queue(queue) {
                return self.end_loop();
            }
            let check = element::kind(&entry) == Some(Kind::Install)
                && element::is_steam_managed_externally(&entry);
            if self.is_live(&entry) || check {
                if !self.is_current(&entry) {
                    self.current = None;
                }
                if changed {
                    self.emit();
                    self.publish();
                }
                if !self.is_live(&entry) {
                    self.check_head(pass, entry);
                }
                return;
            }
            return self.start_or_defer(pass, entry).await;
        }
    }

    /// Asks the host whether the Steam install at the head is already a current full install: Steam
    /// may have done it while the element was queued. An update is not asked about.
    fn check_head(&self, pass: Pass, head: Json) {
        let answer = self.ctx.host.steam_head_installed(head.clone());
        let reports = self.reports.clone();
        let exiting = self.ctx.shutdown.token();
        tokio::spawn(async move {
            tokio::select! {
                () = exiting.cancelled() => {}
                installed = answer => {
                    let _ = reports.send(Report::HeadChecked {
                        pass,
                        element: head,
                        installed,
                    });
                }
            }
        });
    }

    async fn head_checked(&mut self, pass: Pass, checked: Json, installed: bool) {
        // The answer is about the element that was the head when it was asked. If the head has moved
        // since, look at the new one.
        let head = match self.queue.first() {
            Some(head) if element::same_entry(head, &checked) => head.clone(),
            _ => return self.advance(pass).await,
        };
        if self.is_live(&head) {
            return;
        }
        if !installed {
            // A pause, or a lost connection, may have arrived while the host was answering.
            if self.held_offline || element::user_paused(&head) {
                return self.advance(pass).await;
            }
            return self.start_or_defer(pass, head).await;
        }
        let app = element::app_name(&head).unwrap_or_default().to_owned();
        if self.is_current(&head) {
            self.current = None;
        }
        // Dropped, and not recorded as finished: it installed nothing.
        let runner = element::runner(&head);
        if !self.remove_from_queue(&app, runner, true) {
            return self.end_loop();
        }
        self.advance(pass).await;
    }

    /// Starts the run of `head`, the first element of the queue, unless it is deferred or the app is
    /// offline.
    async fn start_or_defer(&mut self, pass: Pass, mut head: Json) {
        // Also reached after a wait, which a quit may have arrived in.
        if self.is_quitting() {
            return self.end_loop();
        }
        if self.is_deferred(&head) {
            // A persisted Steam head is offered for resuming and not started unattended (D-03).
            let app = element::app_name(&head).unwrap_or_default().to_owned();
            self.current = Some(head);
            self.log(
                Level::Info,
                &format!(
                    "{app} is a persisted Steam queue head — surfacing as resumable, NOT auto-resuming on launch (debug/steam-install-slow-start Thread B)"
                ),
            );
            self.state = QueueState::Idle;
            self.emit();
            return self.publish();
        }
        // Started offline it would fail its run's check and leave the queue as an error (D-02).
        if pass != Pass::Alone && !self.ctx.host.online() {
            return self.hold_offline(head);
        }
        element::set_start_time(&mut head, self.ctx.clock.now_ms());
        let mut queue = self.queue.clone();
        queue[0] = head.clone();
        if !self.save_queue(queue) {
            return self.end_loop();
        }
        self.current = Some(head.clone());
        self.state = QueueState::Running;
        self.emit();
        self.publish();
        let app = element::app_name(&head).unwrap_or_default().to_owned();
        self.generation += 1;
        let generation = self.generation;
        self.latest.insert(app.clone(), generation);
        // Every caller has established that the head is not live, so a run of it still in flight
        // is an aborted one.
        if self.in_flight(&app) {
            // The run a pause or a cancel aborted has not let go of the app yet.
            self.queued.insert(app, QueuedStart { element: head });
            return;
        }
        self.start_run(generation, head).await;
    }

    /// Holds the queue for the connection. Nothing is persisted and the online edge lifts it (D-02).
    fn hold_offline(&mut self, head: Json) {
        self.log(
            Level::Info,
            "System offline, holding the queued downloads until it is online",
        );
        self.current = Some(head);
        self.state = QueueState::Paused;
        self.held_offline = true;
        self.emit();
        self.publish();
    }

    /// Spawns the run of `element` and returns once it has been polled for the first time, so what a
    /// run does before its first wait is done before the loop takes its next command (as in the TS,
    /// where that part was synchronous). The run itself is not waited for.
    async fn start_run(&mut self, generation: u64, element: Json) {
        let id = self.next_run;
        self.next_run += 1;
        let cancel = self.ctx.shutdown.token().child_token();
        let (events, events_rx) = mpsc::channel(WATCHDOG_EVENT_CAPACITY);
        let (polled, first_poll) = oneshot::channel();
        // In flight from before the runner is called until the report is sent (D-15).
        let registrant = self.ctx.shutdown.register("downloads-run");

        let ctx = self.ctx.clone();
        let run = tokio::spawn({
            let element = element.clone();
            let cancel = cancel.clone();
            async move {
                let kind = element::kind(&element).unwrap_or(Kind::Update);
                let run = run_element(&ctx, &element, kind, cancel, events_rx);
                signal_first_poll(run, polled).await
            }
        });
        let reports = self.reports.clone();
        tokio::spawn(async move {
            // A run that panicked still has to report, or its loop would never end.
            let outcome = run.await.unwrap_or_else(|error| RunOutcome {
                error: Some(RunError {
                    message: format!("the run task failed: {error}"),
                    ..RunError::default()
                }),
                ..RunOutcome::of(DmStatus::Error)
            });
            let _ = reports.send(Report::RunSettled { run: id, outcome });
            drop(registrant);
        });

        self.runs.push(InFlight {
            id,
            generation,
            stop: None,
            requeued: None,
            element,
            cancel,
            events,
        });
        let _ = first_poll.await;
    }

    /// What the TS loop did when its awaited run returned.
    async fn settled(&mut self, id: u64, outcome: RunOutcome) {
        let Some(index) = self.runs.iter().position(|run| run.id == id) else {
            return;
        };
        let InFlight {
            generation,
            stop,
            requeued,
            mut element,
            ..
        } = self.runs.remove(index);
        let app = element::app_name(&element).unwrap_or_default().to_owned();
        // Ahead of everything else and whatever the outcome: a run the quit ended did not fail and
        // did not finish (D-02). A cancelled one's entry has left the queue, so it is only recorded,
        // unless it is superseded: then the cancel recorded it, or the download was asked for again
        // and its new run is recorded.
        if self.is_quitting() {
            if stop != Some(Stop::Cancelled) {
                self.log(
                    Level::Info,
                    &format!("The app is quitting; {app} stays in the download queue"),
                );
            } else if !self.is_superseded(&app, generation) {
                element::set_end_time(&mut element, self.ctx.clock.now_ms());
                self.record_run(element, stop, &outcome);
            }
            return;
        }
        if self.is_superseded(&app, generation) {
            return self.superseded(&app).await;
        }
        if !self.in_flight(&app) {
            self.latest.remove(&app);
        }
        if self.ctx.shutdown.token().is_cancelled() && outcome.status != DmStatus::Done {
            // The exit cancelled it. Settling it would take the download out of the queue, which
            // a cancelled one has left already.
            if stop == Some(Stop::Cancelled) {
                element::set_end_time(&mut element, self.ctx.clock.now_ms());
                self.record_run(element, stop, &outcome);
            } else {
                self.log(
                    Level::Info,
                    &format!("The app is exiting; {app} stays in the download queue"),
                );
            }
            return self.end_loop();
        }
        element::set_end_time(&mut element, self.ctx.clock.now_ms());
        // A run that finished is finished, whether or not a pause raced its last moments.
        let done = outcome.status == DmStatus::Done && !outcome.unreported;
        let held = stop == Some(Stop::Paused) && !done;
        process_notification(&self.ctx, &element, &outcome, held);
        // A download the pause held stays where it is, and the queue goes past it.
        if held {
            return self.advance(Pass::Next).await;
        }
        // The redistributables run again when a game queued while they ran needs more of them.
        if done && is_redist(&element) && self.gained_dependencies(&element) {
            return self.advance(Pass::Next).await;
        }
        // It is over. A cancel still on its way from an open dialog must not find it, or it would
        // delete what was just installed. A download queued again is not over.
        if requeued.is_none() && self.is_current(&element) {
            self.current = None;
        }
        let runner = element::runner(&element).map(str::to_owned);
        self.record_run(element, stop, &outcome);
        match requeued {
            Some(asked) => self.keep_queued_again(&asked),
            None => {
                if !self.remove_from_queue(&app, runner.as_deref(), false) {
                    return self.end_loop();
                }
            }
        }
        self.advance(Pass::Next).await;
    }

    /// Records how the run of `element` ended. A cancelled one that did not finish is recorded as
    /// cancelled, whatever it answered, and the GOG redistributables then not at all.
    fn record_run(&mut self, element: Json, stop: Option<Stop>, outcome: &RunOutcome) {
        // A run deferred to a guided setup installed nothing, so it is not history.
        if outcome.deferred_to_setup {
            return;
        }
        let done = outcome.status == DmStatus::Done && !outcome.unreported;
        let status = if stop == Some(Stop::Cancelled) && !done {
            if is_redist(&element) {
                return;
            }
            Some(DmStatus::Abort)
        } else {
            (!outcome.unreported).then_some(outcome.status)
        };
        self.add_to_finished(element, status, done && outcome.unconfirmed);
    }

    /// Notes on every cancelled run of `element`'s entry that the download was asked for again.
    fn queued_again(&mut self, element: &Json) {
        for run in &mut self.runs {
            if run.stop == Some(Stop::Cancelled) && element::same_entry(&run.element, element) {
                run.requeued = Some(element.clone());
            }
        }
    }

    /// The end of a cancelled run whose download was queued again as `asked`. The run sent its own
    /// `done` as it ended, so a download that waits for its turn is shown as queued again.
    fn keep_queued_again(&self, asked: &Json) {
        let queued = self.queue.iter().find(|e| element::same_entry(e, asked));
        // Not in the queue yet while its size is being looked up.
        let entry = queued.unwrap_or(asked);
        if !element::user_paused(entry) {
            self.send_queued(entry);
        }
        self.emit();
        self.publish();
    }

    /// Whether the queued entry of `ran` lists a dependency that `ran` did not have.
    fn gained_dependencies(&self, ran: &Json) -> bool {
        let had = element::dependencies(ran);
        let queued = self.queue.iter().find(|e| element::same_entry(e, ran));
        queued.is_some_and(|queued| {
            element::dependencies(queued)
                .iter()
                .any(|dependency| !had.contains(dependency))
        })
    }

    fn in_flight(&self, app: &str) -> bool {
        let mut runs = self.runs.iter();
        runs.any(|run| element::app_name(&run.element) == Some(app))
    }

    /// The end of a run that a later start of its app has superseded. The download is not over, so
    /// nothing is said, recorded or removed; the app is free now, so the queued run starts.
    async fn superseded(&mut self, app: &str) {
        if self.in_flight(app) || self.ctx.shutdown.token().is_cancelled() {
            return;
        }
        let queued = self.queued.remove(app);
        let head = self.queue.first().cloned();
        match (queued, head, self.latest.get(app).copied()) {
            (Some(queued), Some(head), Some(generation))
                if self.state == QueueState::Running && element::app_name(&head) == Some(app) =>
            {
                if head == queued.element {
                    self.start_run(generation, head).await;
                } else {
                    // Replaced by a re-enqueue while it waited, so it is stamped and published anew.
                    self.start_or_defer(Pass::Next, head).await;
                }
            }
            // The head the start was queued for has left the queue since.
            _ => {
                self.latest.remove(app);
                self.advance(Pass::Next).await;
            }
        }
    }

    /// Drops the start queued for `app`, if there is one. The run it was queued behind is the app's
    /// latest again, so that run's settle is processed and moves the queue on.
    fn unqueue(&mut self, app: &str) {
        if self.queued.remove(app).is_none() {
            return;
        }
        let in_flight = self
            .runs
            .iter()
            .filter(|run| element::app_name(&run.element) == Some(app))
            .map(|run| run.generation)
            .max();
        if let Some(generation) = in_flight {
            self.latest.insert(app.to_owned(), generation);
        }
    }

    /// Pauses the current download, and answers whether it did. An empty queue is left as it is:
    /// paused, it would hold back the next download that is added. A head that is not running yet
    /// (the persisted one before the startup resume, a deferred Steam head) is paused like a running
    /// one. What runs instead is the caller's to start.
    ///
    /// `by_user` marks the head so the pause outlives the process (D-01). A pause that arrives once
    /// the app is quitting is part of the quit, whoever sent it.
    fn pause(&mut self, by_user: bool) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        if let Some(current) = self.current.clone() {
            self.stop(&current, Stop::Paused);
        }
        if by_user && !self.is_quitting() && !self.head_is_user_paused() {
            let mut queue = self.queue.clone();
            if element::set_user_paused(&mut queue[0]) && !self.save_queue(queue.clone()) {
                // Kept in memory, or the queue would start it again at once.
                self.queue = queue;
            }
        }
        self.state = QueueState::Paused;
        self.emit();
        self.publish();
        true
    }

    /// Resumes the current download: its pause and its deferral, and the offline hold.
    async fn resume(&mut self) {
        if self.is_quitting() {
            return;
        }
        self.resumed = true;
        self.held_offline = false;
        if let Some(head) = self.queue.first().cloned() {
            self.queued_again(&head);
            self.end_deferral(&head);
            let mut queue = self.queue.clone();
            // Ahead of the start: a Steam head is asked about first, and a quit in that wait must
            // not find the pause still persisted.
            if element::strip_user_paused(&mut queue[0]) && !self.save_queue(queue) {
                return;
            }
        }
        self.advance(Pass::Next).await;
    }

    /// Resumes one download by name. The current one is resumed as [`Actor::resume`] does it; any
    /// other waits its turn, and nothing that is running is interrupted.
    async fn resume_entry(&mut self, app: &str, runner: &str) {
        if self.is_quitting() {
            return;
        }
        let index = self
            .queue
            .iter()
            .position(|e| element::app_name(e) == Some(app) && element::runner(e) == Some(runner));
        let Some(index) = index else {
            return;
        };
        if index == 0 {
            return self.resume().await;
        }
        let entry = self.queue[index].clone();
        self.queued_again(&entry);
        self.end_deferral(&entry);
        let mut queue = self.queue.clone();
        if element::strip_user_paused(&mut queue[index]) && !self.save_queue(queue) {
            return;
        }
        self.emit();
        self.publish();
        self.send_queued(&self.queue[index]);
        self.resumed = true;
        if self.queued.is_empty() && self.runs.iter().all(|run| run.stop.is_some()) {
            self.advance(Pass::Next).await;
        }
    }

    async fn connectivity(&mut self, online: bool) {
        if !online && self.state == QueueState::Running {
            self.log(Level::Info, "System offline, auto-pausing downloads");
            if !self.queue.is_empty() {
                self.held_offline = true;
                self.pause(false);
            }
        } else if online && self.held_offline {
            self.log(Level::Info, "System online, auto-resuming downloads");
            self.held_offline = false;
            self.advance(Pass::Next).await;
        }
    }

    /// Signals the abort of whatever is running, for a quit. Nothing is persisted or published:
    /// the elements stay as they are for the next process.
    fn abort_for_quit(&mut self) {
        if !self.is_quitting() {
            return;
        }
        let running: Vec<Json> = self
            .runs
            .iter()
            .filter(|run| run.stop.is_none())
            .map(|run| run.element.clone())
            .collect();
        for element in running {
            self.stop(&element, Stop::Paused);
        }
    }

    /// Stops `element`'s download: the abort registered for its app, the runner's own stop, the
    /// token of every run of it in flight, and any start queued behind one.
    fn stop(&mut self, element: &Json, why: Stop) {
        self.ctx.runner.abort(element);
        self.ctx.runner.stop(element);
        self.mark_stopped(element, why);
        if let Some(app) = element::app_name(element) {
            self.unqueue(app);
        }
    }

    fn mark_stopped(&mut self, element: &Json, why: Stop) {
        for run in &mut self.runs {
            if element::same_entry(&run.element, element) {
                run.stop = run.stop.max(Some(why));
                // This cancel takes back whatever had been asked for.
                if why == Stop::Cancelled {
                    run.requeued = None;
                }
                run.cancel.cancel();
            }
        }
    }

    /// Cancels the download of `app` on `runner`, which is the one the user was asked about. The
    /// question can have stood for any length of time: a download that has left the queue since is
    /// over, and neither it nor whatever is downloading now is touched. Only the current download,
    /// or one that has started, has files on disk that are its to delete.
    async fn cancel(&mut self, app: &str, runner: &str, remove_downloaded: bool) {
        let named =
            |e: &Json| element::app_name(e) == Some(app) && element::runner(e) == Some(runner);
        let Some(queued) = self.queue.iter().find(|e| named(e)).cloned() else {
            return;
        };
        let current = self.current.clone().filter(|e| named(e));
        let started = current.is_some() || element::start_time(&queued).is_some();
        let target = current.clone().unwrap_or(queued);
        for dlc in element::install_dlcs(&target) {
            let mut queued = self.queue.iter();
            let entry = queued
                .find(|e| element::app_name(e) == Some(dlc) && element::runner(e) == Some(runner))
                .cloned();
            if self.remove_from_queue(dlc, Some(runner), true) {
                if let Some(entry) = entry {
                    self.record_cancelled(entry);
                }
            }
        }
        let running = self
            .runs
            .iter()
            .any(|run| run.stop.is_none() && element::same_entry(&run.element, &target));
        if running || (current.is_some() && self.state == QueueState::Running) {
            self.stop(&target, Stop::Cancelled);
        } else {
            // A paused run is stopped already: its end is now a cancel's.
            self.mark_stopped(&target, Stop::Cancelled);
        }
        if current.is_some() {
            self.unqueue(app);
        }
        // Read only now: the DLC entries that left above may have been ahead of it.
        let index = self.queue.iter().position(&named);
        let entry = index.map(|index| self.queue[index].clone());
        // Forced: a cancelled Steam download never gets a `done` from Steam's poller.
        let removed = self.remove_from_queue(app, Some(runner), true);
        if current.is_some() {
            self.current = None;
        }
        if remove_downloaded && started {
            self.delete_cancelled(target.clone());
        }
        // An entry that could not be removed is still queued, and nobody asked for it to run.
        if let (true, Some(index), Some(entry)) = (removed, index, entry) {
            self.record_cancelled(entry);
            self.advance_after_removal(index, &target).await;
        }
    }

    /// Deletes what a cancelled download left behind, off the loop, and tells the user when a Steam
    /// download's files were kept or could not be deleted. The notice carries the game's title and
    /// fixed copy, never a path or a reason.
    fn delete_cancelled(&self, element: Json) {
        let app = element::app_name(&element).unwrap_or_default().to_owned();
        let external = element::is_steam_managed_externally(&element);
        let runner = element::runner(&element).unwrap_or_default();
        let known = known_title(&self.ctx, &element, runner, &app);
        let title = shown_title(&self.ctx, known);
        let registrant = self.ctx.shutdown.register("downloads-cancel-delete");
        let delete = self.ctx.host.cancel_delete(element);
        let ctx = self.ctx.clone();
        tokio::spawn(async move {
            let body = match delete.await {
                CancelDelete::Refused if !external => {
                    ctx.host.log(
                        Level::Error,
                        &format!("Could not remove cancelled download folder for {app}"),
                    );
                    None
                }
                CancelDelete::Refused => Some((
                    "gamelib:notify.steamCancelDelete.refused",
                    "Couldn't delete the downloaded files. Some or all of them may still be on disk.",
                )),
                CancelDelete::KeptSharedDirectory if external => Some((
                    "gamelib:notify.steamCancelDelete.keptShared",
                    "Download removed. Its folder was kept because another Steam game uses it.",
                )),
                CancelDelete::KeptSharedDirectory
                | CancelDelete::NothingToDelete
                | CancelDelete::Done => None,
            };
            if let Some((key, default)) = body {
                let body = (ctx.catalog)().t_unescaped(key, default, &Map::new());
                ctx.host.notify(&title, &body);
            }
            drop(registrant);
        });
    }

    /// Hands `event` to every run in flight. Each run's watchdog ignores an event for another app.
    fn forward(&self, event: WatchdogEvent) {
        let app = match &event {
            WatchdogEvent::Progress { app_name, .. }
            | WatchdogEvent::AwaitingUser { app_name, .. } => app_name.clone(),
        };
        for run in &self.runs {
            if element::app_name(&run.element) != Some(app.as_str()) {
                continue;
            }
            // An update has no watchdog and drops its receiver, which is not worth a line.
            if let Err(mpsc::error::TrySendError::Full(_)) = run.events.try_send(event.clone()) {
                self.log(
                    Level::Warning,
                    &format!("Dropped a progress event for {app}: the run is not reading them"),
                );
            }
        }
    }
}

/// Whether `element` names no app or no runner.
fn is_malformed(element: &Json) -> bool {
    element::app_name(element).unwrap_or_default().is_empty() || element::runner(element).is_none()
}

/// The app name the shell queues the GOG redistributables under.
const REDIST_APP: &str = "gog-redist";

/// Whether `element` is the GOG redistributables entry.
fn is_redist(element: &Json) -> bool {
    element::runner(element) == Some("gog") && element::app_name(element) == Some(REDIST_APP)
}

/// Whether `element` is a game that waits for the redistributables: a Windows GOG game not marked as
/// needing none. It reads the element alone, so it also holds after a restart.
fn needs_redist(element: &Json) -> bool {
    element::runner(element) == Some("gog")
        && element::app_name(element) != Some(REDIST_APP)
        && element::platform(element).is_some_and(|p| p.eq_ignore_ascii_case("windows"))
        && !element::needs_no_redist(element)
}

/// Adds to `into` the dependencies of `from` that it does not list.
fn add_dependencies(into: &mut Json, from: &Json) {
    let mut all: Vec<String> = element::dependencies(into)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let had = all.len();
    for dependency in element::dependencies(from) {
        if !all.iter().any(|listed| listed == dependency) {
            all.push(dependency.to_owned());
        }
    }
    if all.len() != had {
        element::set_dependencies(into, &all);
    }
}

/// Drives `future` to its end, sending on `polled` once its first poll has returned.
async fn signal_first_poll<F: Future>(future: F, polled: oneshot::Sender<()>) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut polled = Some(polled);
    std::future::poll_fn(move |cx| {
        let poll: Poll<F::Output> = future.as_mut().poll(cx);
        if let Some(polled) = polled.take() {
            let _ = polled.send(());
        }
        poll
    })
    .await
}
