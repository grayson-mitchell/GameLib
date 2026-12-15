//! The crate-owned tokio runtime the bridged launch sessions' tasks run on (96.2 plan-time decision Q7).
//!
//! It is not the helper runtime ([`crate::helper`]'s two `steambridge-helper` workers). A session task can block a
//! worker briefly (the deadline effect's kill, an exit settle, a `spawn_blocking` join), and two games may run at
//! once, each with its deadline effect and settle, so sessions get four workers of their own rather than starving
//! the helper's readiness waits (RESEARCH Pitfall 4).
//!
//! It is built lazily on the first session task and never at boot (the Rust shutdown convention's bounded-boot
//! rule). A session task never calls `BridgeEngine::op` on one of these workers (Pitfall 5: `dispatch_sync` answers
//! `wrong-thread` there, and on a `spawn_blocking` pool thread too); it goes through a plain OS thread of its own.

use std::future::Future;
use std::sync::OnceLock;

use gamelib_core::process::BoxFuture;
use tokio::runtime::{Builder, Handle, Runtime};

static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();

/// Whether the session runtime has been built. Reads the cell and builds nothing: the bounded-boot rule's test that a boot
/// path stayed lazy (97.3-06, RESEARCH Pitfall 3).
pub fn is_built() -> bool {
    matches!(RUNTIME.get(), Some(Ok(_)))
}

/// The session runtime: four workers, thread name `steambridge-session`, all drivers enabled. `Err` carries the
/// build failure text once, for every later caller.
pub fn runtime() -> Result<&'static Runtime, String> {
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(4)
                .thread_name("steambridge-session")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Starts `work` as a task and answers a future of its output, `None` when the task panicked or was dropped with its
/// runtime. The task runs on the runtime the caller is already on (a session task), else on the session runtime, so a
/// production port can start a child from a plain port call without owning a tokio dependency (96.2-10). `Err` carries
/// the session runtime's build failure.
pub fn spawn_joined<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> Result<BoxFuture<Option<T>>, String> {
    let handle = match Handle::try_current() {
        Ok(handle) => handle.spawn(work),
        Err(_) => runtime()?.spawn(work),
    };
    Ok(Box::pin(async move { handle.await.ok() }))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_joined_task_runs_off_a_plain_thread_and_answers_its_output() {
        let joined = spawn_joined(async { 7_u32 }).expect("starts");
        assert_eq!(
            runtime().expect("builds").block_on(joined),
            Some(7),
            "the output comes back"
        );
        let panicked = spawn_joined(async { panic!("a task that fails") }).expect("starts");
        assert_eq!(
            runtime().expect("builds").block_on(panicked),
            None::<()>,
            "a panic reads as no output"
        );
    }

    #[test]
    fn the_runtime_is_built_once_and_its_workers_are_named() {
        let a = runtime().expect("builds") as *const Runtime;
        let b = runtime().expect("builds") as *const Runtime;
        assert_eq!(a, b, "one runtime for the process");
        let (tx, rx) = std::sync::mpsc::channel();
        runtime().expect("builds").spawn(async move {
            let _ = tx.send(std::thread::current().name().map(str::to_string));
        });
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Ok(Some("steambridge-session".to_string()))
        );
    }
}
