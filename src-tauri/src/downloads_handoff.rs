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
// No caller yet: the cutover (93-17) puts the runner in the `DownloadsCtx`.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::DmStatus;
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunOutcome};
use gamelib_steamlaunch::install_route::RouteAnswer;
use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::downloads_steam::{outcome_of_result, BridgeHandOff};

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

struct SidecarFrames;

impl Frames for SidecarFrames {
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

impl BridgeHandOff for FrameHandOff {
    fn run_router(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        self.run("router", element, Value::Null, cancel)
    }

    fn install(
        &self,
        element: Json,
        answer: RouteAnswer,
        native_orphan: bool,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        let answer = json!({
            "route": "bridge",
            "forceWindowsViaBottle": answer.force_windows_via_bottle,
            "nativeOrphan": native_orphan,
        });
        self.run("install", element, answer, cancel)
    }

    fn update(
        &self,
        element: Json,
        unattended: bool,
        opt_in_dlc: Option<Vec<u32>>,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        let ids = opt_in_dlc.map(|ids| ids.iter().map(u32::to_string).collect::<Vec<String>>());
        let answer = json!({ "unattended": unattended, "optInDlc": ids });
        self.run("update", element, answer, cancel)
    }

    fn settle(
        &self,
        element: Json,
        result: Value,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        self.run("settle", element, json!({ "result": result }), cancel)
    }

    fn live_run(&self, app: &str) -> bool {
        self.inner.lock().apps.contains_key(app)
    }

    fn cancel_run(&self, app: &str) -> bool {
        let Some(token) = self.inner.lock().apps.get(app).cloned() else {
            return false;
        };
        self.inner.send_cancel(&token);
        true
    }

    fn run_begins(&self, app: &str) {
        self.inner.lock().answered.remove(app);
    }

    fn owns_stop(&self, app: &str) -> bool {
        let state = self.inner.lock();
        state.apps.contains_key(app) || state.answered.contains(app)
    }
}

/// The process's one hand-off: the Steam runner sends through it and the settled op answers into it.
pub(crate) fn hand_off() -> FrameHandOff {
    static HAND_OFF: OnceLock<FrameHandOff> = OnceLock::new();
    HAND_OFF
        .get_or_init(|| {
            FrameHandOff::over(
                Arc::new(SidecarFrames),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downloads_runners::ShellRunner;
    use crate::downloads_steam::{Steam, SteamRunner};
    use gamelib_downloads::ports::Runner;
    use gamelib_downloads::watchdog::{with_stall_timeout, INSTALL_NO_PROGRESS_TIMEOUT};
    use gamelib_steamlaunch::install_route::InstallAnswer;
    use gamelib_steamlaunch::update_route::UpdateAnswer;
    use std::time::Duration;

    /// The frames a hand-off sent, in order.
    #[derive(Default)]
    struct Recorded {
        sent: Mutex<Vec<(&'static str, Value)>>,
    }

    impl Frames for Recorded {
        fn send(&self, channel: &'static str, payload: Value) {
            self.sent.lock().unwrap().push((channel, payload));
        }
    }

    impl Recorded {
        fn frames(&self) -> Vec<(&'static str, Value)> {
            self.sent.lock().unwrap().clone()
        }
    }

    fn rig() -> (FrameHandOff, Arc<Recorded>) {
        let frames = Arc::new(Recorded::default());
        let hand_off = FrameHandOff::over(frames.clone(), Shutdown::new());
        hand_off.inner.lock().ready = true;
        (hand_off, frames)
    }

    fn element(app: &str) -> Json {
        serde_json::from_value::<Value>(json!({
            "type": "install",
            "params": { "appName": app, "runner": "steam", "path": "/games" },
        }))
        .map(Json::from)
        .unwrap()
    }

    fn block<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(future)
    }

    /// Lets every spawned task run as far as it can.
    async fn settle_tasks() {
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
    }

    fn token_of(frame: &(&'static str, Value)) -> String {
        frame.1["runToken"].as_str().unwrap().to_owned()
    }

    fn answer(hand_off: &FrameHandOff, token: &str, result: Value) -> Result<Value, String> {
        settled_over(hand_off, &[json!({ "runToken": token, "result": result })])
    }

    fn install(hand_off: &FrameHandOff, cancel: &CancellationToken) -> BoxFuture<RunOutcome> {
        hand_off.install(
            element("620"),
            RouteAnswer {
                force_windows_via_bottle: true,
            },
            true,
            cancel.clone(),
        )
    }

    #[test]
    fn an_install_sends_one_run_frame_and_ends_with_the_settled_result() {
        block(async {
            let (hand_off, frames) = rig();
            let run = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            let sent = frames.frames();
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].0, "downloadsBridgeRun");
            assert_eq!(
                sent[0].1,
                json!({
                    "runToken": "dl-1",
                    "mode": "install",
                    "element": element("620").to_value(),
                    "answer": {
                        "route": "bridge",
                        "forceWindowsViaBottle": true,
                        "nativeOrphan": true,
                    },
                })
            );
            assert!(!run.is_finished());
            let reply = answer(
                &hand_off,
                "dl-1",
                json!({ "status": "done", "deferredToSetup": true }),
            );
            assert_eq!(reply, Ok(Value::Null));
            let outcome = run.await.unwrap();
            assert_eq!(outcome.status, DmStatus::Done);
            assert!(outcome.deferred_to_setup);
        });
    }

    #[test]
    fn every_run_has_its_own_token_and_an_error_answer_keeps_its_text() {
        block(async {
            let (hand_off, frames) = rig();
            let first = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            let second = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            let tokens: Vec<String> = frames.frames().iter().map(token_of).collect();
            assert_eq!(tokens, ["dl-1", "dl-2"]);
            answer(
                &hand_off,
                "dl-2",
                json!({ "status": "error", "error": "no engine" }),
            )
            .unwrap();
            let outcome = second.await.unwrap();
            assert_eq!(outcome.status, DmStatus::Error);
            assert_eq!(outcome.error.unwrap().message, "no engine");
            assert!(!first.is_finished());
            first.abort();
        });
    }

    #[test]
    fn an_unknown_token_and_a_replayed_token_are_refused() {
        block(async {
            let (hand_off, _frames) = rig();
            let unknown = Err("downloads_run_settled:unknown-token".to_owned());
            assert_eq!(
                answer(&hand_off, "dl-9", json!({ "status": "done" })),
                unknown
            );
            let run = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            answer(&hand_off, "dl-1", json!({ "status": "abort" })).unwrap();
            assert_eq!(
                answer(&hand_off, "dl-1", json!({ "status": "done" })),
                unknown
            );
            assert_eq!(run.await.unwrap().status, DmStatus::Abort);
        });
    }

    #[test]
    fn the_settled_op_decodes_strictly() {
        let (hand_off, _frames) = rig();
        let refused = Err("downloads_run_settled:bad-args".to_owned());
        for args in [
            vec![],
            vec![json!("dl-1")],
            vec![json!({ "runToken": "dl-1" })],
            vec![json!({ "runToken": 1, "result": {} })],
            vec![json!({ "runToken": "dl-1", "result": "done" })],
            vec![json!({ "runToken": "dl-1", "result": {}, "more": 1 })],
            vec![json!({ "runToken": "dl-1", "result": {} }), json!({})],
        ] {
            assert_eq!(settled_over(&hand_off, &args), refused, "{args:?}");
        }
    }

    #[test]
    fn the_exit_ends_a_waiting_run_as_an_abort() {
        block(async {
            let frames = Arc::new(Recorded::default());
            let shutdown = Shutdown::new();
            let hand_off = FrameHandOff::over(frames, shutdown.clone());
            let run = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            shutdown.token().cancel();
            assert_eq!(run.await.unwrap().status, DmStatus::Abort);
            assert!(hand_off.inner.lock().runs.is_empty());
        });
    }

    fn cancel_frame(token: &str) -> (&'static str, Value) {
        ("downloadsBridgeCancel", json!({ "runToken": token }))
    }

    #[test]
    fn each_mode_sends_its_own_answer() {
        block(async {
            let (hand_off, frames) = rig();
            let token = CancellationToken::new();
            let runs = [
                hand_off.run_router(element("620"), token.clone()),
                hand_off.update(element("620"), false, None, token.clone()),
                hand_off.update(element("620"), true, Some(vec![730, 740]), token.clone()),
                hand_off.settle(
                    element("620"),
                    json!({ "status": "error", "timedOut": true }),
                    token.clone(),
                ),
            ];
            let mut spawned = Vec::new();
            for run in runs {
                spawned.push(tokio::spawn(run));
                settle_tasks().await;
            }
            let sent: Vec<(Value, Value)> = frames
                .frames()
                .into_iter()
                .map(|(_, frame)| (frame["mode"].clone(), frame["answer"].clone()))
                .collect();
            assert_eq!(
                sent,
                [
                    (json!("router"), Value::Null),
                    (
                        json!("update"),
                        json!({ "unattended": false, "optInDlc": null })
                    ),
                    (
                        json!("update"),
                        json!({ "unattended": true, "optInDlc": ["730", "740"] })
                    ),
                    (
                        json!("settle"),
                        json!({ "result": { "status": "error", "timedOut": true } })
                    ),
                ]
            );
            answer(
                &hand_off,
                "dl-4",
                json!({ "status": "error", "timedOut": true }),
            )
            .unwrap();
            let settled = spawned.pop().unwrap().await.unwrap();
            assert!(settled.error.unwrap().timed_out);
            for run in spawned {
                run.abort();
            }
        });
    }

    #[test]
    fn a_cancel_sends_one_frame_and_the_run_ends_as_the_abort_it_is_answered() {
        block(async {
            let (hand_off, frames) = rig();
            let cancel = CancellationToken::new();
            let run = tokio::spawn(install(&hand_off, &cancel));
            settle_tasks().await;
            cancel.cancel();
            settle_tasks().await;
            assert!(hand_off.cancel_run("620"));
            settle_tasks().await;
            assert_eq!(frames.frames()[1..], [cancel_frame("dl-1")]);
            assert!(!run.is_finished());
            answer(&hand_off, "dl-1", json!({ "status": "abort" })).unwrap();
            assert_eq!(run.await.unwrap().status, DmStatus::Abort);
        });
    }

    #[test]
    fn a_run_is_live_only_while_it_holds_its_token() {
        block(async {
            let (hand_off, frames) = rig();
            assert!(!hand_off.live_run("620"));
            assert!(!hand_off.cancel_run("620"));
            assert!(frames.frames().is_empty());
            let run = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            assert!(hand_off.live_run("620"));
            assert!(!hand_off.live_run("730"));
            assert!(hand_off.cancel_run("620"));
            assert_eq!(frames.frames()[1..], [cancel_frame("dl-1")]);
            answer(&hand_off, "dl-1", json!({ "status": "abort" })).unwrap();
            assert!(!hand_off.live_run("620"));
            assert!(!hand_off.cancel_run("620"));
            run.await.unwrap();
        });
    }

    #[test]
    fn a_dropped_run_leaves_no_token() {
        block(async {
            let (hand_off, _frames) = rig();
            let run = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            assert_eq!(hand_off.inner.lock().runs.len(), 1);
            run.abort();
            settle_tasks().await;
            let state = hand_off.inner.lock();
            assert!(state.runs.is_empty());
            assert!(state.apps.is_empty());
        });
    }

    #[test]
    fn the_stop_is_the_listeners_while_a_run_is_live_and_after_it_answered() {
        block(async {
            let (hand_off, _frames) = rig();
            assert!(!hand_off.owns_stop("620"));
            let run = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            assert!(hand_off.owns_stop("620"));
            answer(&hand_off, "dl-1", json!({ "status": "error" })).unwrap();
            run.await.unwrap();
            assert!(hand_off.owns_stop("620"));
            assert!(!hand_off.owns_stop("730"));
            hand_off.run_begins("620");
            assert!(!hand_off.owns_stop("620"));
        });
    }

    #[test]
    fn the_sidecars_eof_ends_every_run_as_an_error_and_later_runs_at_once() {
        block(async {
            let (hand_off, frames) = rig();
            let first = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            let second = tokio::spawn(install(&hand_off, &CancellationToken::new()));
            settle_tasks().await;
            assert_eq!(hand_off.sidecar_gone(), 2);
            assert_eq!(first.await.unwrap().status, DmStatus::Error);
            assert_eq!(second.await.unwrap().status, DmStatus::Error);
            // Nobody ran a Stop for them.
            assert!(!hand_off.owns_stop("620"));
            let late = install(&hand_off, &CancellationToken::new()).await;
            assert_eq!(late.status, DmStatus::Error);
            assert_eq!(frames.frames().len(), 2);
            assert_eq!(hand_off.sidecar_gone(), 0);
        });
    }

    #[test]
    fn frames_before_ready_are_held_and_go_out_in_order() {
        block(async {
            let frames = Arc::new(Recorded::default());
            let hand_off = FrameHandOff::over(frames.clone(), Shutdown::new());
            let cancel = CancellationToken::new();
            let run = tokio::spawn(install(&hand_off, &cancel));
            settle_tasks().await;
            cancel.cancel();
            settle_tasks().await;
            assert!(frames.frames().is_empty());
            hand_off.sidecar_ready();
            let channels: Vec<&str> = frames.frames().iter().map(|frame| frame.0).collect();
            assert_eq!(channels, ["downloadsBridgeRun", "downloadsBridgeCancel"]);
            run.abort();
        });
    }

    #[test]
    fn a_full_hold_drops_its_oldest_frame_and_ends_that_run() {
        block(async {
            let frames = Arc::new(Recorded::default());
            let hand_off = FrameHandOff::over(frames.clone(), Shutdown::new());
            let mut runs = Vec::new();
            for _ in 0..=MAX_HELD_FRAMES {
                runs.push(tokio::spawn(install(&hand_off, &CancellationToken::new())));
                settle_tasks().await;
            }
            assert_eq!(hand_off.inner.lock().held.len(), MAX_HELD_FRAMES);
            assert_eq!(runs.remove(0).await.unwrap().status, DmStatus::Error);
            hand_off.sidecar_ready();
            assert_eq!(frames.frames().len(), MAX_HELD_FRAMES);
            assert_eq!(token_of(&frames.frames()[0]), "dl-2");
            for run in runs {
                run.abort();
            }
        });
    }

    /// A Steam whose install route answers the bridge at once, with no native run anywhere.
    struct BridgeRouted;

    impl Steam for BridgeRouted {
        fn orphan(&self, _app: String) -> BoxFuture<Result<bool, String>> {
            Box::pin(std::future::ready(Ok(false)))
        }

        fn install(&self, _app: String, _args: Value) -> BoxFuture<Result<InstallAnswer, String>> {
            Box::pin(std::future::ready(Ok(InstallAnswer::Route {
                answer: RouteAnswer {
                    force_windows_via_bottle: false,
                },
                native_orphan: false,
            })))
        }

        fn update(&self, _app: String, _args: Value) -> BoxFuture<Result<UpdateAnswer, String>> {
            Box::pin(std::future::pending())
        }

        fn stop(&self, _app: String) -> BoxFuture<Result<(), String>> {
            Box::pin(std::future::ready(Ok(())))
        }

        fn running(&self, _app: &str) -> bool {
            false
        }

        fn cancel(&self, _app: &str) -> bool {
            false
        }
    }

    #[test]
    fn trip_during_hand_off_sends_cancel() {
        block(async {
            let (hand_off, frames) = rig();
            let shutdown = hand_off.inner.shutdown.clone();
            let runner = ShellRunner::new().with_steam(SteamRunner::over(
                Arc::new(BridgeRouted),
                Arc::new(hand_off.clone()),
                shutdown,
            ));
            let element = element("620");
            let cancel = CancellationToken::new();
            let mut run = runner.install(element.clone(), cancel.clone());
            let (_events, events) = tokio::sync::mpsc::channel(1);
            let started = tokio::time::Instant::now();
            let ended =
                with_stall_timeout("620", &mut run, events, &runner, &element, &|_, _| {}).await;
            let trip = ended.err().expect("the window ran out");
            assert_eq!(started.elapsed(), INSTALL_NO_PROGRESS_TIMEOUT);
            assert!(trip
                .message("stall")
                .contains("no progress observed for 480s"));
            assert_eq!(
                frames.frames().iter().map(|f| f.0).collect::<Vec<_>>(),
                ["downloadsBridgeRun", "downloadsBridgeCancel"]
            );
            assert_eq!(
                frames.frames()[1],
                cancel_frame(&token_of(&frames.frames()[0]))
            );

            // What the run owner does after a trip: it cancels the run's token and lets the run unwind.
            cancel.cancel();
            let unwinding = tokio::spawn(run);
            settle_tasks().await;
            assert_eq!(frames.frames().len(), 2);
            answer(&hand_off, "dl-1", json!({ "status": "abort" })).unwrap();
            tokio::time::timeout(Duration::from_secs(1), unwinding)
                .await
                .unwrap()
                .unwrap();
        });
    }
}
