//! The download manager's temporary hand-off to the TypeScript bridge drivers (Phase 93, STO-04, D-17; deleted in Phase 98).
//!
//! What of a queued Steam install or update only the TypeScript can still run leaves as one one-way frame,
//! `downloadsBridgeRun {runToken, mode, element, answer}`, and comes back as one TypeScript-to-Rust op,
//! `downloads_run_settled {runToken, result}`. That pair is the recorded, temporary exception to "Rust never calls TS";
//! nothing here polls the sidecar or waits on any other answer.
//!
//! **Lifetime of a token.** A token is minted per run and removed by whichever comes first: its settled op, the sidecar's
//! EOF, or the drop of the run's future. A second settle of a token is refused.
//!
//! **Cancel.** `downloadsBridgeCancel {runToken}` is sent once per token, by whichever comes first: the run's own cancel
//! token or the abort registry's [`BridgeHandOff::cancel_run`] (the stall watchdog). The run then waits on for its answer.
//!
//! **Stop.** The listener runs the router's Stop itself, before it answers, so the shell's Steam Stop is skipped for an app
//! whose run is here or was answered from here ([`BridgeHandOff::owns_stop`]).
//!
//! **Exit.** A run holds a shutdown `Registrant` for as long as it waits and ends on the shutdown token. Nothing here
//! spawns a child or owns a timer.

// 2026-12-21 (98.3-07, task 1): the Steam runner no longer sends through this; task 2 of the same plan deletes it.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::DmStatus;
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunOutcome};
use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::downloads_steam::outcome_of_result;

/// The frame that starts a handed-off run. Keep in lockstep with `sidecarInternal.ts` (`downloadsBridgeRun`).
const RUN_FRAME: &str = "downloadsBridgeRun";

/// The frame that cancels a handed-off run. Keep in lockstep with `sidecarInternal.ts` (`downloadsBridgeCancel`).
const CANCEL_FRAME: &str = "downloadsBridgeCancel";

/// The shutdown registrant a handed-off run holds while it waits for its answer.
const REGISTRANT: &str = "downloads-handoff";

/// Where the frames go. Production is the sidecar's stdin.
pub(crate) trait Frames: Send + Sync + 'static {
    /// Sends one one-way frame whose single argument is `payload`.
    fn send(&self, channel: &'static str, payload: Value);
}

struct HandoffFrames;

impl Frames for HandoffFrames {
    fn send(&self, channel: &'static str, payload: Value) {
        crate::engine_dispatch::send_frame_to_sidecar(channel, vec![payload]);
    }
}

/// Most frames held for the sidecar's READY, as `gog_dispatch::MAX_HELD_HAND_OFFS` bounds the GOG hand-offs (T-93-29).
const MAX_HELD_FRAMES: usize = 16;

struct Held {
    token: String,
    channel: &'static str,
    payload: Value,
}

struct Run {
    app: String,
    /// The run frame has been sent (or held), so a cancel frame can follow it.
    sent: bool,
    cancel_sent: bool,
    answer: oneshot::Sender<Value>,
}

#[derive(Default)]
struct State {
    next: u64,
    runs: HashMap<String, Run>,
    /// The token of the run in flight for each app, from the moment its run frame is out.
    apps: HashMap<String, String>,
    /// The apps whose last handed-off run was answered by the listener, which ran their Stop before it answered.
    answered: HashSet<String>,
    /// The sidecar's READY line arrived and the held frames are out: a frame goes out at once.
    ready: bool,
    /// The sidecar's stdout has ended: nobody is left to run anything.
    dead: bool,
    held: Vec<Held>,
}

impl State {
    /// Takes `token`'s run out, with its app's index entry.
    fn remove(&mut self, token: &str) -> Option<Run> {
        let run = self.runs.remove(token)?;
        if self.apps.get(&run.app).is_some_and(|held| held == token) {
            self.apps.remove(&run.app);
        }
        Some(run)
    }
}

/// What a run that nobody can answer any more ends with.
fn lost() -> Value {
    json!({ "status": "error" })
}

struct Inner {
    frames: Arc<dyn Frames>,
    shutdown: Shutdown,
    state: Mutex<State>,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sends a frame of `token`'s run, or holds it until READY. The write is outside the lock: it can block on a stalled
    /// pipe. A hold that is full drops its oldest frame, and that frame's run ends as an error instead of waiting for an
    /// answer to a frame nobody will read.
    fn send(&self, token: &str, channel: &'static str, payload: Value) {
        let now = {
            let mut state = self.lock();
            if state.ready {
                Some(payload)
            } else {
                if state.held.len() >= MAX_HELD_FRAMES {
                    let dropped = state.held.remove(0);
                    state.remove(&dropped.token);
                    crate::shell_log(
                        "downloads hand-off frames: held frames reached the cap, the oldest was dropped",
                    );
                }
                state.held.push(Held {
                    token: token.to_owned(),
                    channel,
                    payload,
                });
                None
            }
        };
        if let Some(payload) = now {
            self.frames.send(channel, payload);
        }
    }

    /// Sends `token`'s cancel frame, once. Nothing is sent for a run that has ended or whose run frame is not out yet.
    fn send_cancel(&self, token: &str) {
        let owed = match self.lock().runs.get_mut(token) {
            Some(run) if run.sent && !run.cancel_sent => {
                run.cancel_sent = true;
                true
            }
            _ => false,
        };
        if owed {
            self.send(token, CANCEL_FRAME, json!({ "runToken": token }));
        }
    }
}

/// Removes a run's token when the run's future ends, however it ends.
struct TokenGuard {
    inner: Arc<Inner>,
    token: String,
}

impl Drop for TokenGuard {
    fn drop(&mut self) {
        drop(self.inner.lock().remove(&self.token));
    }
}

/// The hand-off over one frame sender. Clones share their runs.
#[derive(Clone)]
pub(crate) struct FrameHandOff {
    inner: Arc<Inner>,
}

impl FrameHandOff {
    pub(crate) fn over(frames: Arc<dyn Frames>, shutdown: Shutdown) -> FrameHandOff {
        FrameHandOff {
            inner: Arc::new(Inner {
                frames,
                shutdown,
                state: Mutex::new(State::default()),
            }),
        }
    }

    /// Sends one run frame and waits for its settled op.
    fn run(
        &self,
        mode: &'static str,
        element: Json,
        answer: Value,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        let inner = Arc::clone(&self.inner);
        Box::pin(async move {
            let app = gamelib_downloads::element::app_name(&element)
                .unwrap_or_default()
                .to_owned();
            let registrant = inner.shutdown.register(REGISTRANT);
            let exit = inner.shutdown.token();
            let (sender, mut settled) = oneshot::channel();
            let token = {
                let mut state = inner.lock();
                if state.dead {
                    return outcome_of_result(&lost(), cancel.is_cancelled());
                }
                state.next += 1;
                let token = format!("dl-{}", state.next);
                state.answered.remove(&app);
                state.runs.insert(
                    token.clone(),
                    Run {
                        app: app.clone(),
                        sent: false,
                        cancel_sent: false,
                        answer: sender,
                    },
                );
                token
            };
            let guard = TokenGuard {
                inner: Arc::clone(&inner),
                token: token.clone(),
            };
            inner.send(
                &token,
                RUN_FRAME,
                json!({
                    "runToken": token,
                    "mode": mode,
                    "element": element.to_value(),
                    "answer": answer,
                }),
            );
            {
                let mut state = inner.lock();
                if let Some(run) = state.runs.get_mut(&token) {
                    run.sent = true;
                    state.apps.insert(app, token.clone());
                }
            }
            let mut cancel_seen = false;
            let outcome = loop {
                tokio::select! {
                    biased;
                    answered = &mut settled => {
                        // No value is a sender that went without one: the run frame was dropped from a full hold.
                        let result = answered.unwrap_or_else(|_| lost());
                        break outcome_of_result(&result, cancel.is_cancelled());
                    }
                    _ = exit.cancelled() => break RunOutcome::of(DmStatus::Abort),
                    _ = cancel.cancelled(), if !cancel_seen => {
                        cancel_seen = true;
                        inner.send_cancel(&token);
                    }
                }
            };
            drop(guard);
            drop(registrant);
            outcome
        })
    }

    /// Takes the answer of one run. `false` when no run holds `token`: it never existed, or it has already ended.
    fn settle_token(&self, token: &str, result: Value) -> bool {
        let run = {
            let mut state = self.inner.lock();
            let Some(run) = state.remove(token) else {
                return false;
            };
            // Before the run is woken: what it does next asks whether the Stop is owed.
            state.answered.insert(run.app.clone());
            run
        };
        // A receiver that is gone is a run whose future was dropped a moment ago: the token was still its own.
        let _ = run.answer.send(result);
        true
    }

    /// The sidecar is gone: every run in flight ends as an error, and so does every run that begins before a READY.
    /// Answers how many it ended.
    pub(crate) fn sidecar_gone(&self) -> usize {
        let runs = {
            let mut state = self.inner.lock();
            state.dead = true;
            state.ready = false;
            state.held.clear();
            state.apps.clear();
            std::mem::take(&mut state.runs)
        };
        let count = runs.len();
        for run in runs.into_values() {
            let _ = run.answer.send(lost());
        }
        count
    }

    /// READY: sends what was held, in order, then lets frames out at once. A frame produced while the held ones are
    /// going out joins the hold, so it cannot overtake them. Blocks on the writes, so it is not for the reader thread.
    pub(crate) fn sidecar_ready(&self) {
        loop {
            let held = {
                let mut state = self.inner.lock();
                state.dead = false;
                if state.held.is_empty() {
                    state.ready = true;
                    return;
                }
                std::mem::take(&mut state.held)
            };
            for frame in held {
                self.inner.frames.send(frame.channel, frame.payload);
            }
        }
    }
}

/// The process's one hand-off: the Steam runner sends through it and the settled op answers into it.
pub(crate) fn hand_off() -> FrameHandOff {
    static HAND_OFF: OnceLock<FrameHandOff> = OnceLock::new();
    HAND_OFF
        .get_or_init(|| {
            FrameHandOff::over(
                Arc::new(HandoffFrames),
                gamelib_core::shutdown::global().clone(),
            )
        })
        .clone()
}

/// Releases the frames held for READY, from a thread of their own: READY arrives on the sidecar's stdout reader, and a
/// blocking write to the sidecar's stdin there could deadlock against a sidecar blocked writing stdout. No `Registrant`: it
/// sends at most [`MAX_HELD_FRAMES`] one-way frames and ends on its own.
pub(crate) fn on_sidecar_ready_downloads() {
    let hand_off = hand_off();
    let spawned = std::thread::Builder::new()
        .name("downloads-held-frames".to_owned())
        .spawn(move || hand_off.sidecar_ready());
    if spawned.is_err() {
        crate::shell_log("downloads hand-off frames: the release thread did not start");
    }
}

/// The sidecar's stdout ended (T-93-28). Answers how many handed-off runs it ended.
pub(crate) fn on_sidecar_eof_downloads() -> usize {
    hand_off().sidecar_gone()
}

/// `[{ runToken, result }]`, exactly: one object with those two members, a string and an object (T-93-27).
fn decode_settled(args: &[Value]) -> Option<(String, Value)> {
    let [Value::Object(request)] = args else {
        return None;
    };
    if request.len() != 2 {
        return None;
    }
    let token = request.get("runToken")?.as_str()?;
    let result = request.get("result").filter(|result| result.is_object())?;
    Some((token.to_owned(), result.clone()))
}

fn settled_over(hand_off: &FrameHandOff, args: &[Value]) -> Result<Value, String> {
    let (token, result) =
        decode_settled(args).ok_or_else(|| "downloads_run_settled:bad-args".to_owned())?;
    if !hand_off.settle_token(&token, result) {
        return Err("downloads_run_settled:unknown-token".to_owned());
    }
    Ok(Value::Null)
}

/// The `downloads_run_settled` `rustInvoke` arm: the TypeScript's answer to one `downloadsBridgeRun` frame.
pub(crate) fn rpc_downloads_run_settled(args: &[Value]) -> Result<Value, String> {
    settled_over(&hand_off(), args)
}
