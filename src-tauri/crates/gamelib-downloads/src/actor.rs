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
//! Whether a loop is the startup one travels with its continuation, as the TS `isStartup` local did.
//!
//! It does what the TS did on every recorded scenario, except where the case's entry in
//! `tests/fixtures/golden/queue/deltas.json` says it fixes a TS defect (D-11).
//!
//! A pause the user pressed is persisted as `userPaused` on the head (D-01). A queue that boots with
//! such a head is paused until the user resumes it. A pause made for any other reason, a lost
//! connection or a quit, is not persisted (D-02).
//!
//! A startup resume that finds the app offline holds the head as an auto-pause instead of starting
//! it, so coming online resumes it. A Steam head is deferred before that point and is not held (D-03).
//!
//! A quit is the handle's quitting flag, not a command: a run the exit ends may settle before
//! [`Command::MarkQuitting`] is received, and a full channel drops that command altogether. Once the
//! flag is set no run is started and no settle finishes, records or removes anything, so the head
//! is still queued for the next process to resume.
//!
//! An app has one run at a time. A resume that arrives before the run a pause aborted has settled
//! queues its start behind that run, and every start, queued or not, takes the next generation
//! number. A settle whose generation is older than its app's latest is superseded: it starts the
//! queued run and records nothing. A pause, a cancel, a stall trip and a quit take no generation, so
//! the settle of the run they end is processed like any other.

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
use crate::notify::process_notification;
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
        pause_holds: startup_state == QueueState::Paused,
        auto_paused: false,
        held_at_startup: false,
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
        redist: Result<Option<Json>, String>,
    },
    /// The host said whether the Steam install at the head is already installed.
    HeadChecked {
        startup: bool,
        element: Json,
        installed: bool,
    },
    /// Run `run` ended.
    RunSettled { run: u64, outcome: RunOutcome },
}

/// One run that has been started and has not reported back: its app's in-flight marker.
struct InFlight {
    id: u64,
    /// The generation it was started as.
    generation: u64,
    /// Whether a pause or a cancel has stopped it. Such a run is only unwinding, so its app's next
    /// run may be queued behind it.
    aborted: bool,
    /// Whether the loop that started it is the startup one.
    startup: bool,
    /// The element as it was when the run started, with its `startTime`.
    element: Json,
    cancel: CancellationToken,
    events: mpsc::Sender<WatchdogEvent>,
}

/// A start waiting for the aborted run of the same app to settle.
struct QueuedStart {
    startup: bool,
    /// The head as it was stamped and published when the start was queued.
    element: Json,
}

struct Actor {
    ctx: DownloadsCtx,
    store: DownloadStore,
    queue: Vec<Json>,
    state: QueueState,
    /// A pause nobody has lifted yet: not a resume, and not a cancel of the download it was made
    /// on. Nothing is started while it holds, including a head whose check the pause overtook.
    pause_holds: bool,
    /// The element a pause acts on, and the only one a cancel may delete the files of: the
    /// persisted head at boot, then whatever a loop last started or deferred. It is cleared when its
    /// download settles and leaves the queue.
    current: Option<Json>,
    /// The pause was the connectivity monitor's, so coming back online resumes it.
    auto_paused: bool,
    /// The auto-pause is the startup resume's, made because the app was offline, so what coming
    /// online resumes is still the startup loop.
    held_at_startup: bool,
    /// The first [`Command::Startup`] has been handled, so the prune has run.
    started_up: bool,
    /// The queue this process booted with: what an earlier one left behind. Until
    /// [`Command::Startup`] these are the startup resume's to start, or a resume's, and are held
    /// offline like it; only these are deferred as persisted Steam downloads (D-03).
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
            Command::Remove { app_name } => {
                self.remove_from_queue(&app_name, None, false);
            }
            Command::Pause => {
                self.pause(true);
            }
            Command::Resume => self.resume(false).await,
            Command::Cancel {
                app_name,
                runner,
                remove_downloaded,
            } => self.cancel(&app_name, &runner, remove_downloaded),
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
                        self.pause_holds = false;
                        self.publish();
                    }
                }
                // Only an idle queue is resumed: an enqueue may have started it already, and a
                // head the user paused stays paused (D-04, D-08).
                if self.state == QueueState::Idle {
                    self.advance(true).await;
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
                startup,
                element,
                installed,
            } => self.head_checked(startup, element, installed).await,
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
        self.queue = queue;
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
        self.queue = queue;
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
        let (Some(app), Some(runner)) = (element::app_name(&element), element::runner(&element))
        else {
            self.log(Level::Error, "Can not add undefined element to queue!");
            return;
        };
        let mut status = json!({ "appName": app, "runner": runner, "status": "queued" });
        if let Some(path) = element::install_path(&element) {
            status["folder"] = json!(path);
        }
        let is_gog = runner == "gog";
        // Not while another operation holds the title: the frame would replace that operation's
        // tile, and a busy run sends no `done` to take `queued` down again. The element is still
        // queued and still runs its turn.
        if !self.ctx.runner.busy(&element) {
            self.ctx.emitter.game_status(Json::from(status));
        }

        if self.queue.iter().any(|e| element::same_entry(e, &element)) {
            self.add(element, None).await;
            return;
        }
        let host = self.ctx.host.clone();
        let reports = self.reports.clone();
        let exiting = self.ctx.shutdown.token();
        tokio::spawn(async move {
            let lookups = async {
                let size = host.size_text(element.clone()).await;
                let redist = if is_gog {
                    host.gog_redist_element(element.clone()).await
                } else {
                    Ok(None)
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

    async fn sized(
        &mut self,
        mut element: Json,
        size: Result<String, String>,
        redist: Result<Option<Json>, String>,
    ) {
        let size = size.unwrap_or_else(|error| {
            self.log(
                Level::Warning,
                &format!("Could not read the download size: {error}"),
            );
            "?? MB".to_owned()
        });
        element::set_size(&mut element, &size);
        let redist = redist.unwrap_or_else(|error| {
            self.log(
                Level::Warning,
                &format!("Could not queue the GOG redistributables: {error}"),
            );
            None
        });
        self.add(element, redist).await;
    }

    /// Puts `element` in the queue, in place of the entry for the same app and runner or at the end
    /// behind `redist`, and starts the queue when it is idle. The queue is read here, after any
    /// lookup, so what changed during the lookup is kept.
    async fn add(&mut self, mut element: Json, redist: Option<Json>) {
        // Only a pause marks an element, whatever the caller sent.
        element::strip_user_paused(&mut element);
        let title = element::game_info_title(&element)
            .or_else(|| element::app_name(&element))
            .unwrap_or_default()
            .to_owned();
        let mut queue = self.queue.clone();
        match queue.iter().position(|e| element::same_entry(e, &element)) {
            Some(index) => {
                // Queueing a paused download again does not resume it.
                if element::user_paused(&queue[index]) {
                    element::set_user_paused(&mut element);
                }
                queue[index] = element;
            }
            None => {
                queue.extend(redist);
                queue.push(element);
            }
        }
        if !self.save_queue(queue) {
            return;
        }
        self.log(
            Level::Info,
            &format!("{title}  was added to the download queue."),
        );
        self.emit();
        self.publish();
        if self.state == QueueState::Idle || (self.current.is_none() && !self.pause_holds) {
            self.advance(false).await;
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
            queue.remove(index);
            if !self.save_queue_after_removal(queue) {
                return false;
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

    fn add_to_finished(&mut self, mut element: Json, status: Option<DmStatus>) {
        // History is not paused.
        element::strip_user_paused(&mut element);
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
                .any(|run| !run.aborted && element::app_name(&run.element) == app)
    }

    /// The top of the TS `initQueue` loop: does with the head what it asks for, up to the next
    /// thing that has to be waited for. Nothing, not even the state, changes for a head that is
    /// already live: its own settle moves the queue on.
    async fn advance(&mut self, startup: bool) {
        loop {
            // A quit or an exit starts nothing new. What is queued stays queued.
            if self.is_quitting() || self.ctx.shutdown.token().is_cancelled() {
                return self.end_loop();
            }
            let Some(head) = self.queue.first().cloned() else {
                return self.end_loop();
            };
            if element::app_name(&head).unwrap_or_default().is_empty()
                || element::runner(&head).is_none()
            {
                // It could be neither run nor removed by name, and would stay the head for ever.
                self.log(
                    Level::Error,
                    "Dropped a queued download element that names no app or no runner",
                );
                let mut queue = self.queue.clone();
                queue.remove(0);
                if !self.save_queue_after_removal(queue) {
                    return self.end_loop();
                }
                self.emit();
                self.publish();
                continue;
            }
            if self.is_live(&head) {
                return;
            }
            // A persisted download waits for the startup resume, which prunes the queue first and
            // defers a Steam one (D-03). An enqueue, or the end of a run, is not that resume.
            if !self.started_up && !self.resumed && self.is_persisted(&head) {
                return self.end_loop();
            }
            if element::kind(&head) == Some(Kind::Install)
                && element::is_steam_managed_externally(&head)
            {
                return self.check_head(startup, head);
            }
            return self.start_or_defer(startup, head).await;
        }
    }

    /// Asks the host whether the Steam install at the head is already a current full install: Steam
    /// may have done it while the element was queued. An update is not asked about.
    fn check_head(&self, startup: bool, head: Json) {
        let answer = self.ctx.host.steam_head_installed(head.clone());
        let reports = self.reports.clone();
        let exiting = self.ctx.shutdown.token();
        tokio::spawn(async move {
            tokio::select! {
                () = exiting.cancelled() => {}
                installed = answer => {
                    let _ = reports.send(Report::HeadChecked {
                        startup,
                        element: head,
                        installed,
                    });
                }
            }
        });
    }

    async fn head_checked(&mut self, startup: bool, checked: Json, installed: bool) {
        // The answer is about the element that was the head when it was asked. If a cancel or a
        // removal has moved the head since, look at the new one.
        let head = match self.queue.first() {
            Some(head) if element::same_entry(head, &checked) => head.clone(),
            _ => return self.advance(startup).await,
        };
        if self.is_live(&head) {
            return;
        }
        if !installed {
            // A pause, or a lost connection, may have arrived while the host was answering.
            if self.pause_holds {
                return self.end_loop();
            }
            return self.start_or_defer(startup, head).await;
        }
        let app = element::app_name(&head).unwrap_or_default().to_owned();
        if self
            .current
            .as_ref()
            .is_some_and(|current| element::same_entry(current, &head))
        {
            self.current = None;
        }
        // Dropped, and not recorded as finished: it installed nothing.
        let runner = element::runner(&head);
        if !self.remove_from_queue(&app, runner, true) || self.pause_holds {
            return self.end_loop();
        }
        self.advance(startup).await;
    }

    async fn start_or_defer(&mut self, startup: bool, mut head: Json) {
        // Also reached after a wait, which a quit may have arrived in.
        if self.is_quitting() {
            return self.end_loop();
        }
        if startup && element::is_steam_managed_externally(&head) && self.is_persisted(&head) {
            // A persisted Steam head is offered for resuming and not started unattended (D-03).
            let app = element::app_name(&head).unwrap_or_default().to_owned();
            self.current = Some(head);
            self.log(
                Level::Info,
                &format!(
                    "{app} is a persisted Steam queue head — surfacing as resumable, NOT auto-resuming on launch (debug/steam-install-slow-start Thread B)"
                ),
            );
            self.emit();
            return self.end_loop();
        }
        // A persisted head is held before the startup resume too: a resume in the wait for it would
        // otherwise start it offline, and lose it as a failed download (D-02).
        let unresumed = !self.started_up && self.is_persisted(&head);
        if (startup || unresumed) && !self.ctx.host.online() && !element::user_paused(&head) {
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
            let start = QueuedStart {
                startup,
                element: head,
            };
            self.queued.insert(app, start);
            return;
        }
        self.start_run(startup, generation, head).await;
    }

    /// Holds the head of a startup resume that found the app offline. Started, it would fail its
    /// run's offline check and leave the queue as an error. It is an auto-pause, so nothing is
    /// persisted and the online edge resumes it (D-02).
    fn hold_offline(&mut self, head: Json) {
        self.log(
            Level::Info,
            "System offline, holding the queued downloads until it is online",
        );
        self.current = Some(head);
        self.state = QueueState::Paused;
        self.pause_holds = true;
        self.auto_paused = true;
        self.held_at_startup = true;
        self.emit();
        self.publish();
    }

    /// Spawns the run of `element` and returns once it has been polled for the first time, so what a
    /// run does before its first wait is done before the loop takes its next command (as in the TS,
    /// where that part was synchronous). The run itself is not waited for.
    async fn start_run(&mut self, startup: bool, generation: u64, element: Json) {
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
            aborted: false,
            startup,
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
            startup,
            mut element,
            ..
        } = self.runs.remove(index);
        let app = element::app_name(&element).unwrap_or_default().to_owned();
        // Ahead of everything else and whatever the outcome: a run the quit ended did not fail and
        // did not finish (D-02).
        if self.is_quitting() {
            self.log(
                Level::Info,
                &format!("The app is quitting; {app} stays in the download queue"),
            );
            return;
        }
        match self.latest.get(&app) {
            Some(latest) if generation < *latest => return self.superseded(startup, &app).await,
            _ => {}
        }
        if !self.in_flight(&app) {
            self.latest.remove(&app);
        }
        if self.ctx.shutdown.token().is_cancelled() && outcome.status != DmStatus::Done {
            // The exit cancelled it. Settling it would take the download out of the queue.
            self.log(
                Level::Info,
                &format!("The app is exiting; {app} stays in the download queue"),
            );
            return self.end_loop();
        }
        element::set_end_time(&mut element, self.ctx.clock.now_ms());
        let paused = self.state == QueueState::Paused;
        // A run that finished is finished, whether or not a pause raced its last moments.
        let done = outcome.status == DmStatus::Done && !outcome.unreported;
        process_notification(&self.ctx, &element, &outcome, paused && !done);
        if paused && !done {
            return self.end_loop();
        }
        // It is over. A cancel still on its way from an open dialog must not find it, or it would
        // delete what was just installed.
        if self
            .current
            .as_ref()
            .is_some_and(|current| element::same_entry(current, &element))
        {
            self.current = None;
        }
        let runner = element::runner(&element).map(str::to_owned);
        let user_paused = self
            .queue
            .first()
            .is_some_and(|head| element::same_entry(head, &element) && element::user_paused(head));
        // A run deferred to a guided setup installed nothing, so it is not history.
        if !outcome.deferred_to_setup {
            let status = (!outcome.unreported).then_some(outcome.status);
            self.add_to_finished(element, status);
        }
        if !self.remove_from_queue(&app, runner.as_deref(), false) {
            return self.end_loop();
        }
        if paused {
            return self.pause_outlived_its_download(user_paused);
        }
        self.advance(startup).await;
    }

    /// The end of a run that finished while the queue was paused. Nothing is started: a pause the
    /// user pressed moves to the new head, where it is persisted as it was (D-01). With nothing
    /// left queued there is nothing to hold, and a pause would hold back the next download.
    fn pause_outlived_its_download(&mut self, user_paused: bool) {
        if self.queue.is_empty() {
            self.state = QueueState::Idle;
            self.pause_holds = false;
            self.auto_paused = false;
            self.held_at_startup = false;
            self.emit();
        } else if user_paused {
            let mut queue = self.queue.clone();
            if element::set_user_paused(&mut queue[0]) && self.save_queue(queue) {
                self.emit();
            }
        }
        self.end_loop();
    }

    fn in_flight(&self, app: &str) -> bool {
        let mut runs = self.runs.iter();
        runs.any(|run| element::app_name(&run.element) == Some(app))
    }

    /// The end of a run that a later start of its app has superseded. The download is not over, so
    /// nothing is said, recorded or removed; the app is free now, so the queued run starts.
    async fn superseded(&mut self, startup: bool, app: &str) {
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
                    self.start_run(queued.startup, generation, head).await;
                } else {
                    // Replaced by a re-enqueue while it waited, so it is stamped and published anew.
                    self.start_or_defer(queued.startup, head).await;
                }
            }
            // The head the start was queued for has left the queue since.
            _ => {
                self.latest.remove(app);
                if self.state != QueueState::Paused {
                    self.advance(startup).await;
                }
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

    /// Pauses the queue, and answers whether it did. An empty queue is left as it is: paused, it
    /// would hold back the next download that is added. A head that is not running yet (the
    /// persisted one before the startup resume, a deferred Steam head) is paused like a running one.
    ///
    /// `by_user` marks the head so the pause outlives the process (D-01). A pause that arrives once
    /// the app is quitting is part of the quit, whoever sent it.
    fn pause(&mut self, by_user: bool) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        if let Some(current) = self.current.clone() {
            self.stop(&current);
        }
        if by_user && !self.is_quitting() && !self.head_is_user_paused() {
            let mut queue = self.queue.clone();
            if element::set_user_paused(&mut queue[0]) {
                self.save_queue(queue);
            }
        }
        self.state = QueueState::Paused;
        self.pause_holds = true;
        self.auto_paused = false;
        self.held_at_startup = false;
        self.emit();
        self.publish();
        true
    }

    /// `startup` when what is resumed is a startup loop that was held before it started anything.
    async fn resume(&mut self, startup: bool) {
        if self.is_quitting() {
            return;
        }
        self.resumed = true;
        self.pause_holds = false;
        self.auto_paused = false;
        self.held_at_startup = false;
        let mut queue = self.queue.clone();
        let mut lifted = false;
        for queued in &mut queue {
            lifted |= element::strip_user_paused(queued);
        }
        // Ahead of the start: a Steam head is asked about first, and a quit in that wait must not
        // find the pause still persisted.
        if lifted && !self.save_queue(queue) {
            return;
        }
        self.advance(startup).await;
    }

    async fn connectivity(&mut self, online: bool) {
        if !online && self.state == QueueState::Running {
            self.log(Level::Info, "System offline, auto-pausing downloads");
            self.auto_paused = self.pause(false);
        } else if online && self.auto_paused {
            self.log(Level::Info, "System online, auto-resuming downloads");
            let startup = self.held_at_startup;
            if startup {
                // As the startup resume found it: if the held head has gone and a Steam head is
                // behind it, that one is deferred, and a deferral leaves the queue idle.
                self.state = QueueState::Idle;
            }
            self.resume(startup).await;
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
            .filter(|run| !run.aborted)
            .map(|run| run.element.clone())
            .collect();
        for element in running {
            self.stop(&element);
        }
    }

    /// Stops `element`'s download: the abort registered for its app, the runner's own stop, the
    /// token of every run of it in flight, and any start queued behind one.
    fn stop(&mut self, element: &Json) {
        self.ctx.runner.abort(element);
        self.ctx.runner.stop(element);
        let app = element::app_name(element);
        for run in &mut self.runs {
            if element::app_name(&run.element) == app {
                run.aborted = true;
                run.cancel.cancel();
            }
        }
        if let Some(app) = app {
            self.unqueue(app);
        }
    }

    /// Cancels the download of `app` on `runner`, which is the one the user was asked about. The
    /// question can have stood for any length of time: a download that has left the queue since is
    /// over, and neither it nor whatever is downloading now is touched. One that is queued and is
    /// not the current element has not been started, so it only leaves the queue: nothing on disk
    /// is its to delete.
    fn cancel(&mut self, app: &str, runner: &str, remove_downloaded: bool) {
        let named =
            |e: &Json| element::app_name(e) == Some(app) && element::runner(e) == Some(runner);
        let Some(queued) = self.queue.iter().find(|e| named(e)).cloned() else {
            return;
        };
        let current = self.current.clone().filter(|e| named(e));
        for dlc in element::install_dlcs(current.as_ref().unwrap_or(&queued)) {
            self.remove_from_queue(dlc, Some(runner), true);
        }
        if let Some(current) = &current {
            if self.state == QueueState::Running {
                self.stop(current);
            }
            self.unqueue(app);
        }
        // Forced: a cancelled Steam download never gets a `done` from Steam's poller.
        self.remove_from_queue(app, Some(runner), true);
        let Some(current) = current else {
            return;
        };
        if remove_downloaded {
            self.delete_cancelled(current);
        }
        self.current = None;
        // The pause was this download's.
        self.pause_holds = false;
    }

    /// Deletes what a cancelled download left behind, off the loop, and tells the user when a Steam
    /// download's files were kept or could not be deleted. The notice carries the game's title and
    /// fixed copy, never a path or a reason.
    fn delete_cancelled(&self, element: Json) {
        let app = element::app_name(&element).unwrap_or_default().to_owned();
        let external = element::is_steam_managed_externally(&element);
        let title = self
            .ctx
            .host
            .game_title(element::runner(&element).unwrap_or_default(), &app)
            .filter(|title| !title.is_empty())
            .or_else(|| element::game_info_title(&element).map(str::to_owned))
            .unwrap_or_else(|| app.clone());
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
