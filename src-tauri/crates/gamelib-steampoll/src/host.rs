//! Seams the machines run against. The shell implements these for real; `testing` fakes them.

use crate::events::{AckReply, StateEvent};
use serde_json::{Map, Value};
use std::path::PathBuf;

pub use gamelib_core::clock::Clock;
pub use gamelib_core::process::{BoxFuture, ProcessRunner, RunOutput, StreamingChild};

/// Text of a notification: literal, or an i18n key rendered by gamelib-i18n.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifyText {
    Literal(String),
    Key {
        key: String,
        default: String,
        params: Map<String, Value>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub title: NotifyText,
    pub body: NotifyText,
}

pub trait PollHost: Send + Sync + 'static {
    /// Emit a webview message on `channel` (gameStatusUpdate, progressUpdate, steamRequestNotice).
    fn emit_frontend(&self, channel: &str, args: Vec<Value>);
    fn notify(&self, n: Notification);
    /// Send a state event to the sidecar and wait for its ack (D-05).
    fn state_event(&self, ev: StateEvent) -> BoxFuture<AckReply>;
    fn bridge_helper_path(&self) -> Option<PathBuf>;
    fn shell_pid(&self) -> u32;
}

/// What applying a [`StateEvent`] in process tells the poll (the in-process form of the reply the
/// sidecar acked, D-05). Carried only after the state was applied and its `pushGameToLibrary` emitted.
///
/// `bridge_authoritative` is not carried: the crate never reads it (80-REVIEW Part C).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyOutcome {
    /// The entry's current title (empty when the library holds no such entry).
    pub title: String,
    /// An `installed` event only: the install is a native one on a Mac whose Mach-O arch is not yet known,
    /// so the poll should run the arch probe.
    pub mac_arch_check: bool,
}

/// What a poll is doing, for ordering its statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PollRunKind {
    Install,
    Update,
    Uninstall,
}

/// The identity of one poll run: its kind and the generation the poll gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PollRun {
    pub kind: PollRunKind,
    pub gen: u64,
}

/// The in-process owner of the library state, as the polls see it. The shell wires the library owner
/// (`gamelib-steamlib`) in as the implementation; this crate defines the trait so the dependency points
/// one way, from the owner to the polls.
pub trait StateSink: Send + Sync + 'static {
    /// Applies `ev`. The returned future is ready once the state is applied and the entry pushed to the
    /// renderer (the D-05 order the polls' own `gameStatusUpdate` and notification rely on).
    fn apply(&self, ev: StateEvent) -> BoxFuture<ApplyOutcome>;
    /// A poll's `gameStatusUpdate`, ordered by the run ledger: a status of a run that is no longer the
    /// app's current one, or one ranked below what the run already reported, is dropped.
    fn emit_status(&self, run: PollRun, args: Vec<Value>);
    /// Whether a native install of `app_id` is in flight.
    fn native_in_flight(&self, app_id: &str) -> bool;
}
