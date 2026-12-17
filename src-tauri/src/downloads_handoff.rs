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
//! **Exit.** A run holds a shutdown `Registrant` for as long as it waits and ends on the shutdown token. Nothing here
//! spawns a child or owns a timer.
// No caller yet: the cutover (93-17) puts the runner in the `DownloadsCtx`.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::DmStatus;
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunOutcome};
use gamelib_steamlaunch::install_route::RouteAnswer;
use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::downloads_steam::outcome_of_result;

/// The frame that starts a handed-off run. Keep in lockstep with `sidecarInternal.ts` (`downloadsBridgeRun`).
const RUN_FRAME: &str = "downloadsBridgeRun";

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
    /// The sidecar's READY line arrived and the held frames are out: a frame goes out at once.
    ready: bool,
    held: Vec<Held>,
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
                    state.runs.remove(&dropped.token);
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
}

/// Removes a run's token when the run's future ends, however it ends.
struct TokenGuard {
    inner: Arc<Inner>,
    token: String,
}

impl Drop for TokenGuard {
    fn drop(&mut self) {
        self.inner.lock().runs.remove(&self.token);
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
                state.next += 1;
                let token = format!("dl-{}", state.next);
                state.runs.insert(
                    token.clone(),
                    Run {
                        app,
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
            if let Some(run) = inner.lock().runs.get_mut(&token) {
                run.sent = true;
            }
            let outcome = tokio::select! {
                biased;
                answered = &mut settled => match answered {
                    Ok(result) => outcome_of_result(&result, cancel.is_cancelled()),
                    // The sender went without an answer: the run frame was dropped from a full hold.
                    Err(_) => outcome_of_result(&json!({ "status": "error" }), cancel.is_cancelled()),
                },
                _ = exit.cancelled() => RunOutcome::of(DmStatus::Abort),
            };
            drop(guard);
            drop(registrant);
            outcome
        })
    }

    /// The install the route answered for the bridge.
    pub(crate) fn install(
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

    /// Takes the answer of one run. `false` when no run holds `token`: it never existed, or it has already ended.
    fn settle_token(&self, token: &str, result: Value) -> bool {
        let Some(run) = self.inner.lock().runs.remove(token) else {
            return false;
        };
        // A receiver that is gone is a run whose future was dropped a moment ago: the token was still its own.
        let _ = run.answer.send(result);
        true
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
}
