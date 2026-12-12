//! What is left of the shell's depot surface after Phase 90.1 (90.1-27, SC2).
//!
//! The four `depot_*` rustInvoke channels (`depot_job_run`, `depot_job_cancel`, `depot_finalize`,
//! `depot_manifest_summary`) are retired, and with them the shell's per-call job host that streamed
//! `depotJobEvent` frames to Node and asked Node for CDN tokens and manifest request codes. Depot
//! jobs now run in process in `gamelib-steaminstall`, whose `host.rs` owns the event queue, the
//! token and request-code replies and the install-root guard, with the ported tests
//! (`gamelib-steaminstall/tests/host.rs`). The `gamelib-depot` ops stay for the CLI and that host.
//!
//! Two functions remain: the in-process pin resolver (the macOS bridge helper's pinned
//! libsteam_api.dylib, unrelated to depot jobs; its `steam_api_pin_resolve` rustInvoke channel retired in 96.4-06, no
//! TS sender) and the sidecar-EOF cancel of every registered depot job, which now cancels the in-process ones.
//!
//! Nothing here formats a job, event, token or argument into a log line (T-28-04 / T-73-46).

use super::*;

/// Resolves the pinned libsteam_api.dylib the macOS bridge helper loads (quick 261117-ubb; an in-process function since
/// 96.4-06, when its rustInvoke channel retired). macOS only: every other platform answers `unsupported` without touching
/// the network or the filesystem. The cache and Steam-client paths are derived here from `HOME`; nothing hands over a
/// path. Blocking (a cold fetch), so the helper context calls it from its own worker.
pub(crate) fn resolve_steam_api_pin() -> Result<Value, String> {
    #[cfg(not(target_os = "macos"))]
    {
        serde_json::to_value(gamelib_depot::steam_api_pin::Resolution::unsupported(
            &gamelib_depot::steam_api_pin::PIN,
        ))
        .map_err(|_| "steam_api_pin_resolve:encode".to_string())
    }
    #[cfg(target_os = "macos")]
    {
        use gamelib_depot::steam_api_pin::{layout_for_home, resolve, Resolution, PIN};
        let resolution = match layout_for_home(std::env::var("HOME").ok().as_deref()) {
            None => Resolution::unpinned(&PIN, &["no-home".to_string()]),
            Some(layout) => std::panic::catch_unwind(|| resolve(&layout, &PIN))
                .map_err(|_| "steam_api_pin_resolve:panic".to_string())?,
        };
        serde_json::to_value(resolution).map_err(|_| "steam_api_pin_resolve:encode".to_string())
    }
}

/// Sidecar stdout ended: no response can arrive and no event consumer exists, so every depot job
/// in the `gamelib-depot` registry is cancelled (D-08). Since 90.1-27 those are the in-process jobs
/// `gamelib-steaminstall` runs. Logs the count only.
pub(crate) fn on_sidecar_eof_cancel_jobs() {
    let n = gamelib_depot::registry::cancel_all();
    shell_log(&format!("depot jobs cancelled on sidecar EOF: {n}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depot_eof_cancels_all_jobs() {
        let a = gamelib_depot::registry::register("eof-test-a");
        let b = gamelib_depot::registry::register("eof-test-b");
        on_sidecar_eof_cancel_jobs();
        assert!(a.token.is_cancelled());
        assert!(b.token.is_cancelled());
    }
}
