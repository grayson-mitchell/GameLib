//! The shell's side of the Rust download manager (Phase 93, STO-04): the one slot for the process's [`DownloadsHandle`], the
//! once-per-boot startup trigger and the `downloads_*` `rustInvoke` arms.
//!
//! Every hook here forwards to the handle in [`HANDLE`] and does nothing while the slot is empty. The cutover (93-17) boots the
//! actor and fills it through [`install`]; until then this module changes no behaviour.
//!
//! Each body takes its slot, so the tests run on slots of their own: [`HANDLE`] is shared by every test of the binary.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::handle::{Command, DownloadsHandle};
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::ipc_contract::{
    DownloadsEnqueueArgs, DownloadsInfoArgs, DownloadsIsRunningArgs, DownloadsMarkQuittingArgs,
};

type Slot = OnceLock<DownloadsHandle>;

/// The process's one handle.
static HANDLE: Slot = OnceLock::new();

/// Whether a `frontendReady` has been seen in this process. A renderer reload sends another one.
static STARTUP_LATCH: AtomicBool = AtomicBool::new(false);

/// The wait between the first `frontendReady` and the resume of the persisted queue (D-04), as the TypeScript's was.
const STARTUP_DELAY: Duration = Duration::from_secs(5);

/// The name the startup wait registers with the shutdown (what an exit-deadline line would print).
const STARTUP_REGISTRANT: &str = "downloads-startup";

/// How long `downloads_enqueue` waits for room in the actor's command channel. Well inside the sidecar's own bound for a
/// `rustInvoke` answer.
const ENQUEUE_BOUND: Duration = Duration::from_secs(2);

/// The process's download manager, once [`install`] has run.
#[allow(dead_code)]
pub(crate) fn handle() -> Option<&'static DownloadsHandle> {
    HANDLE.get()
}

/// Puts the booted actor's handle in the slot. The first one wins: `false` when one is already set.
#[allow(dead_code)] // The caller is the cutover (93-17), which boots the actor.
pub(crate) fn install(handle: DownloadsHandle) -> bool {
    HANDLE.set(handle).is_ok()
}

/// Waits `delay`, then asks the actor to resume the persisted queue. An exit that begins first ends it with nothing sent.
///
/// The registrant is held only for the wait (T-93-13). The send after it is raced against the same token, so a full channel
/// delays the command instead of losing it and cannot outlive an exit.
async fn startup_after(slot: &'static Slot, shutdown: Shutdown, delay: Duration) {
    let token = shutdown.token();
    let registrant = shutdown.register(STARTUP_REGISTRANT);
    let waited = tokio::select! {
        biased;
        _ = token.cancelled() => false,
        _ = tokio::time::sleep(delay) => true,
    };
    drop(registrant);
    if !waited {
        return;
    }
    let Some(handle) = slot.get() else {
        return;
    };
    tokio::select! {
        biased;
        _ = token.cancelled() => {}
        sent = handle.send(Command::Startup) => {
            if sent.is_err() {
                shell_eprintln!("[shell] downloads: the startup resume found no actor");
            }
        }
    }
}

/// [`on_frontend_ready`] over its latch, slot, shutdown and runtime.
fn on_frontend_ready_in<F>(
    latch: &AtomicBool,
    slot: &'static Slot,
    shutdown: &Shutdown,
    spawn: impl FnOnce(std::pin::Pin<Box<dyn Future<Output = ()> + Send>>) -> F,
) -> Option<F> {
    if latch.swap(true, Ordering::SeqCst) {
        return None;
    }
    Some(spawn(Box::pin(startup_after(
        slot,
        shutdown.clone(),
        STARTUP_DELAY,
    ))))
}

/// The relay saw the renderer's `frontendReady` (which still goes on to the sidecar). The first one in this process starts
/// the startup wait on the shell's runtime and returns at once; a later one does nothing.
pub(crate) fn on_frontend_ready() {
    drop(on_frontend_ready_in(
        &STARTUP_LATCH,
        &HANDLE,
        gamelib_core::shutdown::global(),
        tauri::async_runtime::spawn,
    ));
}

fn not_ready(op: &str) -> String {
    [op, ":not-ready"].concat()
}

fn enqueue_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    let decoded = DownloadsEnqueueArgs::from_args(args)?;
    let op = "downloads_enqueue";
    if args.len() != 1 || !decoded.element.is_object() {
        return Err([op, ":bad-args"].concat());
    }
    let handle = slot.get().ok_or_else(|| not_ready(op))?;
    let element = Json::from(decoded.element);
    // A `rustInvoke` arm runs on a worker thread of its own, so it can drive the runtime.
    let sent = tauri::async_runtime::block_on(async {
        tokio::time::timeout(ENQUEUE_BOUND, handle.enqueue(element)).await
    });
    match sent {
        Ok(Ok(())) => Ok(Value::Null),
        Ok(Err(_)) => Err([op, ":closed"].concat()),
        Err(_) => Err([op, ":busy"].concat()),
    }
}

fn info_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    DownloadsInfoArgs::from_args(args)?;
    let handle = slot.get().ok_or_else(|| not_ready("downloads_info"))?;
    let snapshot = handle.snapshot();
    let values = |list: &[Json]| list.iter().map(Json::to_value).collect::<Vec<_>>();
    Ok(json!({
        "elements": values(&snapshot.elements),
        "finished": values(&snapshot.finished),
        "state": snapshot.state.as_str(),
    }))
}

fn is_running_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    DownloadsIsRunningArgs::from_args(args)?;
    let handle = slot
        .get()
        .ok_or_else(|| not_ready("downloads_is_running"))?;
    Ok(Value::Bool(handle.is_running()))
}

fn mark_quitting_in(slot: &Slot) -> bool {
    let Some(handle) = slot.get() else {
        return false;
    };
    handle.mark_quitting();
    true
}

fn rpc_mark_quitting_in(slot: &Slot, args: &[Value]) -> Result<Value, String> {
    DownloadsMarkQuittingArgs::from_args(args)?;
    if !mark_quitting_in(slot) {
        return Err(not_ready("downloads_mark_quitting"));
    }
    Ok(Value::Null)
}

/// The `downloads_enqueue` `rustInvoke` arm: hands one queue element to the actor, waiting at most [`ENQUEUE_BOUND`] for room.
pub(crate) fn rpc_downloads_enqueue(args: &[Value]) -> Result<Value, String> {
    enqueue_in(&HANDLE, args)
}

/// The `downloads_info` `rustInvoke` arm: the last published `{ elements, finished, state }`, without waiting on the actor.
pub(crate) fn rpc_downloads_info(args: &[Value]) -> Result<Value, String> {
    info_in(&HANDLE, args)
}

/// The `downloads_is_running` `rustInvoke` arm: whether the last published state is `running`.
pub(crate) fn rpc_downloads_is_running(args: &[Value]) -> Result<Value, String> {
    is_running_in(&HANDLE, args)
}

/// The `downloads_mark_quitting` `rustInvoke` arm. The flag is stored before this answers.
pub(crate) fn rpc_downloads_mark_quitting(args: &[Value]) -> Result<Value, String> {
    rpc_mark_quitting_in(&HANDLE, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_downloads::handle::{ActorEnds, QueueSnapshot, QueueState};

    fn filled(capacity: usize) -> (&'static Slot, ActorEnds) {
        let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
        let (handle, ends) = DownloadsHandle::channel(capacity, QueueSnapshot::default());
        assert!(slot.set(handle).is_ok());
        (slot, ends)
    }

    fn drain(ends: &mut ActorEnds) -> Vec<Command> {
        std::iter::from_fn(|| ends.commands.try_recv().ok()).collect()
    }

    /// Lets the spawned tasks run up to their next wait without moving the paused clock.
    async fn settle() {
        for _ in 0..16 {
            tokio::task::yield_now().await;
        }
    }

    fn run_paused(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime")
            .block_on(test);
    }

    #[test]
    fn two_frontend_ready_calls_send_one_startup_five_seconds_after_the_first() {
        run_paused(async {
            let (slot, mut ends) = filled(8);
            let latch = AtomicBool::new(false);
            let shutdown = Shutdown::new();

            let first = on_frontend_ready_in(&latch, slot, &shutdown, tokio::spawn);
            assert!(first.is_some());
            settle().await;
            tokio::time::advance(Duration::from_secs(3)).await;
            assert!(
                on_frontend_ready_in(&latch, slot, &shutdown, tokio::spawn).is_none(),
                "a second frontendReady starts no second timer"
            );

            tokio::time::advance(Duration::from_millis(1900)).await;
            settle().await;
            assert!(drain(&mut ends).is_empty(), "nothing before 5 s");

            tokio::time::advance(Duration::from_millis(200)).await;
            first.unwrap().await.expect("the timer task ended");
            assert_eq!(drain(&mut ends), vec![Command::Startup]);

            tokio::time::advance(Duration::from_secs(60)).await;
            settle().await;
            assert!(drain(&mut ends).is_empty(), "and nothing after it");
        });
    }

    #[test]
    fn a_shutdown_before_the_five_seconds_sends_no_startup() {
        run_paused(async {
            let (slot, mut ends) = filled(8);
            let shutdown = Shutdown::new();
            let task = tokio::spawn(startup_after(slot, shutdown.clone(), STARTUP_DELAY));
            settle().await;
            tokio::time::advance(Duration::from_secs(2)).await;
            shutdown.token().cancel();
            task.await.expect("the timer task ended");
            tokio::time::advance(Duration::from_secs(10)).await;
            assert!(drain(&mut ends).is_empty());
        });
    }

    #[test]
    fn the_registrant_is_held_only_while_the_timer_waits() {
        run_paused(async {
            // A full channel: the send after the wait is still pending when the registrant is looked at.
            let (slot, mut ends) = filled(1);
            slot.get().unwrap().try_send(Command::Pause).unwrap();
            let shutdown = Shutdown::new();
            let task = tokio::spawn(startup_after(slot, shutdown.clone(), STARTUP_DELAY));
            settle().await;
            tokio::time::advance(STARTUP_DELAY + Duration::from_millis(10)).await;
            settle().await;
            assert!(!task.is_finished(), "the send waits for room");
            assert!(shutdown.drain(Duration::ZERO).is_empty(), "no registrant");
            task.await.expect("the cancel ended the send");
            assert_eq!(drain(&mut ends), vec![Command::Pause]);
        });
    }

    #[test]
    fn a_timer_over_an_empty_slot_ends_quietly() {
        run_paused(async {
            let slot: &'static Slot = Box::leak(Box::new(Slot::new()));
            startup_after(slot, Shutdown::new(), Duration::from_millis(1)).await;
        });
    }

    #[test]
    fn each_arm_answers_not_ready_with_no_handle() {
        let slot = Slot::new();
        assert_eq!(
            enqueue_in(&slot, &[json!({"params": {}})]).unwrap_err(),
            "downloads_enqueue:not-ready"
        );
        assert_eq!(info_in(&slot, &[]).unwrap_err(), "downloads_info:not-ready");
        assert_eq!(
            is_running_in(&slot, &[]).unwrap_err(),
            "downloads_is_running:not-ready"
        );
        assert_eq!(
            rpc_mark_quitting_in(&slot, &[]).unwrap_err(),
            "downloads_mark_quitting:not-ready"
        );
    }

    #[test]
    fn enqueue_hands_the_element_to_the_actor() {
        let (slot, mut ends) = filled(4);
        let element = json!({"type": "install", "params": {"appName": "a"}});
        assert_eq!(enqueue_in(slot, &[element.clone()]).unwrap(), Value::Null);
        assert_eq!(
            drain(&mut ends),
            vec![Command::Enqueue {
                element: Json::from(element)
            }]
        );
    }

    #[test]
    fn enqueue_refuses_what_is_not_one_object() {
        let (slot, mut ends) = filled(4);
        for args in [
            vec![],
            vec![json!("a")],
            vec![json!(null)],
            vec![json!({}), json!({})],
        ] {
            assert_eq!(
                enqueue_in(slot, &args).unwrap_err(),
                "downloads_enqueue:bad-args"
            );
        }
        assert!(drain(&mut ends).is_empty());
    }

    #[test]
    fn enqueue_on_a_closed_channel_answers_closed() {
        let (slot, ends) = filled(4);
        drop(ends);
        assert_eq!(
            enqueue_in(slot, &[json!({})]).unwrap_err(),
            "downloads_enqueue:closed"
        );
    }

    #[test]
    fn info_and_is_running_read_the_published_snapshot() {
        let (slot, ends) = filled(4);
        assert_eq!(
            info_in(slot, &[]).unwrap(),
            json!({"elements": [], "finished": [], "state": "idle"})
        );
        assert_eq!(is_running_in(slot, &[]).unwrap(), json!(false));
        ends.snapshots.send_replace(QueueSnapshot {
            elements: vec![Json::from(json!({"type": "install"}))],
            finished: vec![Json::from(json!({"status": "done"}))],
            state: QueueState::Running,
        });
        assert_eq!(
            info_in(slot, &[]).unwrap(),
            json!({"elements": [{"type": "install"}], "finished": [{"status": "done"}], "state": "running"})
        );
        assert_eq!(is_running_in(slot, &[]).unwrap(), json!(true));
    }
}
