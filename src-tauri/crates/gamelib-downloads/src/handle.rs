//! The public face of the download manager: a clonable [`DownloadsHandle`] over a bounded command
//! channel to the actor, a watch channel of [`QueueSnapshot`]s back, and the shared quitting flag.
//!
//! Reads never wait on the actor's loop: [`DownloadsHandle::snapshot`] and
//! [`DownloadsHandle::is_running`] take the last published snapshot. The quit is not a command
//! either: [`DownloadsHandle::mark_quitting`] stores a flag both sides share before it sends
//! anything, so a full channel, or a run that settles before the command is drained, cannot miss
//! it (D-02, D-15).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_store::json::Json;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::{SendError, TrySendError};
use tokio::sync::watch;

use crate::ports::RunOutcome;
use crate::store::DownloadStore;

/// The TS `DownloadManagerState`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueueState {
    #[default]
    Idle,
    Running,
    Paused,
    Stopped,
}

impl QueueState {
    /// The spelling the renderer receives.
    pub fn as_str(self) -> &'static str {
        match self {
            QueueState::Idle => "idle",
            QueueState::Running => "running",
            QueueState::Paused => "paused",
            QueueState::Stopped => "stopped",
        }
    }
}

/// What the actor last published: the answer to `getDMQueueInformation`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QueueSnapshot {
    pub elements: Vec<Json>,
    pub finished: Vec<Json>,
    pub state: QueueState,
}

/// What the actor is asked to do. Each is applied on the actor's loop, in channel order.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Add `element` to the queue, or replace the entry for the same app and runner.
    Enqueue { element: Json },
    /// Take the element for `app_name` out of the queue.
    Remove { app_name: String },
    /// The user paused the current download.
    Pause,
    /// The user resumed the current download.
    Resume,
    /// The user resumed the download of `app_name` on `runner`.
    ResumeEntry { app_name: String, runner: String },
    /// The user cancelled the download of `app_name` on `runner`, with or without deleting what it
    /// wrote. It names the download the user was asked about, which may be over by now.
    Cancel {
        app_name: String,
        runner: String,
        remove_downloaded: bool,
    },
    /// The once-per-boot resume of the persisted queue (D-03, D-04).
    Startup,
    /// Connectivity changed: `false` holds a running queue, `true` lifts an offline hold.
    Online(bool),
    /// A runner reported progress for `app`; `payload` is the `progressUpdate` payload.
    Progress { app: String, payload: Json },
    /// The run for `app` started (`true`) or stopped (`false`) waiting for the user.
    AwaitingUser { app: String, value: bool },
    /// Wake-up for a quit. The fact itself is the handle's flag, already set when this is sent.
    MarkQuitting,
    /// A bridged Steam run identified by `token` settled outside the runner call that began it.
    BridgeSettled { token: String, result: RunOutcome },
}

/// The actor's ends of a handle's channels and the flag they share.
pub struct ActorEnds {
    /// Commands from every clone of the handle.
    pub commands: mpsc::Receiver<Command>,
    /// Where the actor publishes each new snapshot.
    pub snapshots: watch::Sender<QueueSnapshot>,
    /// The same flag [`DownloadsHandle::mark_quitting`] sets, read by the settle path without a command.
    pub quitting: Arc<AtomicBool>,
}

/// A handle to the download manager. Clones share one actor, one snapshot and one quitting flag.
#[derive(Clone)]
pub struct DownloadsHandle {
    commands: mpsc::Sender<Command>,
    snapshots: watch::Receiver<QueueSnapshot>,
    quitting: Arc<AtomicBool>,
    /// Where [`DownloadsHandle::snapshot`] reads the finished history, once an actor owns a store.
    history: Option<DownloadStore>,
}

impl DownloadsHandle {
    /// A handle whose command channel holds `capacity` commands (at least 1), and the ends the actor
    /// takes. The snapshot reads as `initial` until the actor publishes one.
    pub fn channel(capacity: usize, initial: QueueSnapshot) -> (DownloadsHandle, ActorEnds) {
        let (commands_tx, commands_rx) = mpsc::channel(capacity.max(1));
        let (snapshots_tx, snapshots_rx) = watch::channel(initial);
        let quitting = Arc::new(AtomicBool::new(false));
        (
            DownloadsHandle {
                commands: commands_tx,
                snapshots: snapshots_rx,
                quitting: quitting.clone(),
                history: None,
            },
            ActorEnds {
                commands: commands_rx,
                snapshots: snapshots_tx,
                quitting,
            },
        )
    }

    /// This handle with its snapshot's `finished` read from `store`. The history is cleared by
    /// writing the store, which tells the actor nothing, so what it last published can be older.
    pub(crate) fn reading_history_from(mut self, store: DownloadStore) -> DownloadsHandle {
        self.history = Some(store);
        self
    }

    /// Queues `command`, waiting for room. An error means the actor is gone.
    pub async fn send(&self, command: Command) -> Result<(), SendError<Command>> {
        self.commands.send(command).await
    }

    /// Queues `command` if there is room now. For callers that must not wait.
    pub fn try_send(&self, command: Command) -> Result<(), TrySendError<Command>> {
        self.commands.try_send(command)
    }

    /// Queues a [`Command::Progress`] if there is room for it now, leaving the last quarter of the
    /// channel free. A progress update is replaced by the next one; an edge ([`Command::Online`], the
    /// end of a wait on the user) is not, so a burst of progress must not be what fills the channel.
    pub fn try_send_progress(&self, command: Command) -> Result<(), TrySendError<Command>> {
        if self.commands.capacity() <= self.commands.max_capacity() / 4 {
            return Err(TrySendError::Full(command));
        }
        self.try_send(command)
    }

    /// Queues [`Command::Enqueue`] for `element`, waiting for room.
    pub async fn enqueue(&self, element: Json) -> Result<(), SendError<Command>> {
        self.send(Command::Enqueue { element }).await
    }

    /// The last published queue, history and state. Never waits on the actor, and keeps answering
    /// after the actor is gone.
    pub fn snapshot(&self) -> QueueSnapshot {
        let mut snapshot = self.snapshots.borrow().clone();
        if let Some(store) = &self.history {
            snapshot.finished = store.finished();
        }
        snapshot
    }

    /// Whether the last published state is `running` (the TS `isRunning`). Never waits on the actor.
    pub fn is_running(&self) -> bool {
        self.snapshots.borrow().state == QueueState::Running
    }

    /// Records that the app is quitting. The flag is set before this returns; the
    /// [`Command::MarkQuitting`] that follows only wakes the actor, so a full or closed channel is
    /// ignored. Never waits, and is safe to call from the exit path.
    pub fn mark_quitting(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        let _ = self.commands.try_send(Command::MarkQuitting);
    }

    /// Whether [`DownloadsHandle::mark_quitting`] has been called on any clone of this handle.
    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_snapshot_is_empty_and_idle() {
        let snapshot = QueueSnapshot::default();
        assert!(snapshot.elements.is_empty());
        assert!(snapshot.finished.is_empty());
        assert_eq!(snapshot.state.as_str(), "idle");
    }

    #[test]
    fn a_handle_over_a_closed_channel_answers_its_snapshot() {
        let (handle, ends) = DownloadsHandle::channel(4, QueueSnapshot::default());
        drop(ends);
        assert!(handle.try_send(Command::Startup).is_err());
        assert_eq!(handle.snapshot(), QueueSnapshot::default());
        assert!(!handle.is_running());
    }

    #[test]
    fn a_published_snapshot_is_what_the_handle_reads() {
        let (handle, ends) = DownloadsHandle::channel(4, QueueSnapshot::default());
        let running = QueueSnapshot {
            elements: vec![Json::Null],
            finished: Vec::new(),
            state: QueueState::Running,
        };
        ends.snapshots.send_replace(running.clone());
        assert_eq!(handle.snapshot(), running);
        assert!(handle.is_running());
        // The last publication outlives the actor.
        drop(ends);
        assert_eq!(handle.snapshot(), running);
    }

    #[test]
    fn progress_leaves_room_for_the_edges() {
        let (handle, mut ends) = DownloadsHandle::channel(8, QueueSnapshot::default());
        let progress = || Command::Progress {
            app: "a".to_owned(),
            payload: Json::Null,
        };
        let sent = (0..32)
            .filter(|_| handle.try_send_progress(progress()).is_ok())
            .count();
        assert_eq!(sent, 6);
        handle.try_send(Command::Online(false)).unwrap();
        handle
            .try_send(Command::AwaitingUser {
                app: "a".to_owned(),
                value: false,
            })
            .unwrap();
        let drained: Vec<Command> = std::iter::from_fn(|| ends.commands.try_recv().ok()).collect();
        assert_eq!(drained.len(), 8);
        assert_eq!(drained[6], Command::Online(false));
        handle.try_send_progress(progress()).unwrap();
    }

    #[test]
    fn mark_quitting_with_full_channel() {
        let (handle, mut ends) = DownloadsHandle::channel(1, QueueSnapshot::default());
        let clone = handle.clone();
        handle.try_send(Command::Pause).unwrap();
        assert!(matches!(
            handle.try_send(Command::Resume),
            Err(TrySendError::Full(_))
        ));
        assert!(!handle.is_quitting());

        // No runtime and nobody draining: a `mark_quitting` that waited for room would hang here.
        handle.mark_quitting();

        assert!(handle.is_quitting());
        assert!(clone.is_quitting());
        assert!(ends.quitting.load(Ordering::SeqCst));
        assert_eq!(ends.commands.try_recv().unwrap(), Command::Pause);
        assert!(
            ends.commands.try_recv().is_err(),
            "the wake-up was dropped, not queued"
        );
    }

    #[test]
    fn mark_quitting_wakes_the_actor_after_the_flag_is_set() {
        let (handle, mut ends) = DownloadsHandle::channel(4, QueueSnapshot::default());
        handle.mark_quitting();
        assert!(ends.quitting.load(Ordering::SeqCst));
        assert_eq!(ends.commands.try_recv().unwrap(), Command::MarkQuitting);
    }

    #[test]
    fn mark_quitting_with_the_actor_gone() {
        let (handle, ends) = DownloadsHandle::channel(4, QueueSnapshot::default());
        drop(ends);
        handle.mark_quitting();
        assert!(handle.is_quitting());
    }
}
