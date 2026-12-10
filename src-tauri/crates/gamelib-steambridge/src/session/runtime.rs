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

use std::sync::OnceLock;

use tokio::runtime::{Builder, Runtime};

/// The session runtime: four workers, thread name `steambridge-session`, all drivers enabled. `Err` carries the
/// build failure text once, for every later caller.
pub fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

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
