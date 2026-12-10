//! The crate-owned tokio runtime the helper's tasks run on (96-04, the shape of `gamelib-engine`'s `runtime()`).
//!
//! The helper is a long-lived child whose run outlives the `rustInvoke` call that spawned it, so its task cannot
//! run on a per-call current-thread runtime. This runtime is built lazily, on the first helper spawn, and never
//! at boot: never called at boot (the Rust shutdown convention's bounded-boot rule).

use std::sync::OnceLock;

use tokio::runtime::{Builder, Runtime};

/// The helper runtime: two workers, thread name `steambridge-helper`, all drivers enabled. `Err` carries the
/// build failure text once, for every later caller.
#[allow(dead_code)] // the production spawner calls it from the next commit
pub(crate) fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("steambridge-helper")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_is_built_once_and_runs_a_task() {
        let a = runtime().expect("builds") as *const Runtime;
        let b = runtime().expect("builds") as *const Runtime;
        assert_eq!(a, b, "one runtime for the process");
        let (tx, rx) = std::sync::mpsc::channel();
        runtime().expect("builds").spawn(async move {
            let _ = tx.send(42);
        });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(42));
    }
}
