//! The run ledger: one token per install, update, uninstall or launch run, and the rule that a status
//! can only move its run forward (D-11, D-29).
//!
//! Statuses reach the renderer as `gameStatusUpdate` and nothing orders them: a launch watch that
//! reports `launching` a moment after the game was reported `playing`, or an install poll whose last
//! `installing` lands after `done`, leaves the card showing the older state (the 80 C-WR-01 shape). A
//! run owns a [`RunToken`] and every status of the run is offered to [`RunLedger::status`]:
//!
//! - a status from a token that is not the app's current run is dropped (a newer run has begun, or no
//!   run has);
//! - within the current run a status ranked below the one already accepted is dropped;
//! - a status at the same rank passes, which is how a poll repeats `installing` with new progress.
//!
//! The ranks are per kind: `installing < done`, `updating < done`, `uninstalling < done` and
//! `launching < playing < done`. A status the kind has no rank for (`error`, `abort`, `extracting`)
//! passes without moving the rank: this ledger orders the forward path and does not judge the rest.
//!
//! [`RunLedger::begin_run`] is public so Phase 90 can route the TS emitters through it. In 89 only the
//! Rust poll statuses use it (D-29), wired in 89-14; no TS `gameStatusUpdate` emitter does.

use std::collections::HashMap;

use crate::owner::Owner;

/// What a run is doing. A token of one kind is never the current run of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunKind {
    Install,
    Update,
    Uninstall,
    Launch,
}

/// The identity of one run. Compared whole: the kind and the generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RunToken {
    pub kind: RunKind,
    pub gen: u64,
}

/// How far a run has got. `None` is a status the kind does not rank.
fn rank(kind: RunKind, status: &str) -> Option<u8> {
    match (kind, status) {
        (RunKind::Install, "installing") => Some(1),
        (RunKind::Update, "updating") => Some(1),
        (RunKind::Uninstall, "uninstalling") => Some(1),
        (RunKind::Launch, "launching") => Some(1),
        (RunKind::Launch, "playing") => Some(2),
        (RunKind::Install | RunKind::Update | RunKind::Uninstall, "done") => Some(2),
        (RunKind::Launch, "done") => Some(3),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
struct Current {
    token: RunToken,
    /// The highest rank accepted so far; 0 before the first ranked status.
    rank: u8,
}

/// The current run of every app.
#[derive(Debug, Default)]
pub struct RunLedger {
    runs: HashMap<String, Current>,
    next_gen: u64,
}

impl RunLedger {
    pub fn new() -> RunLedger {
        RunLedger::default()
    }

    /// Begins a run of `kind` for `app_id` with a fresh generation. It replaces the app's current run:
    /// every later status of the run it replaced is dropped.
    pub fn begin_run(&mut self, app_id: &str, kind: RunKind) -> RunToken {
        self.next_gen += 1;
        let token = RunToken {
            kind,
            gen: self.next_gen,
        };
        self.runs
            .insert(app_id.to_string(), Current { token, rank: 0 });
        token
    }

    /// Begins the run `token` names, for a caller that already has an identity of its own (a poll's
    /// `Slot.gen`). A token that is already the app's current run leaves it as it is (its rank is kept);
    /// any other replaces the current run. Fresh generations from [`RunLedger::begin_run`] stay above
    /// every generation given here, so the two sources do not collide.
    pub fn begin_run_with(&mut self, app_id: &str, token: RunToken) {
        self.next_gen = self.next_gen.max(token.gen);
        if self.runs.get(app_id).is_some_and(|c| c.token == token) {
            return;
        }
        self.runs
            .insert(app_id.to_string(), Current { token, rank: 0 });
    }

    /// Offers `status` of the run `token` for `app_id`. True: send it. False: drop it.
    pub fn status(&mut self, app_id: &str, token: RunToken, status: &str) -> bool {
        let Some(current) = self.runs.get_mut(app_id) else {
            return false;
        };
        if current.token != token {
            return false;
        }
        match rank(token.kind, status) {
            None => true,
            Some(r) if r < current.rank => false,
            Some(r) => {
                current.rank = r;
                true
            }
        }
    }

    /// The app's current run, if one has begun.
    pub fn current(&self, app_id: &str) -> Option<RunToken> {
        self.runs.get(app_id).map(|c| c.token)
    }
}

impl Owner {
    /// Begins a run for `app_id` and returns its token (D-11).
    pub fn begin_run(&self, app_id: &str, kind: RunKind) -> RunToken {
        self.inner.lock().runs.begin_run(app_id, kind)
    }

    /// Begins the run `token` names (a poll's own generation).
    pub fn begin_run_with(&self, app_id: &str, token: RunToken) {
        self.inner.lock().runs.begin_run_with(app_id, token);
    }

    /// Whether `status` of the run `token` should be sent. False means drop it.
    pub fn run_status(&self, app_id: &str, token: RunToken, status: &str) -> bool {
        self.inner.lock().runs.status(app_id, token, status)
    }

    /// The app's current run, if any.
    pub fn current_run(&self, app_id: &str) -> Option<RunToken> {
        self.inner.lock().runs.current(app_id)
    }
}
