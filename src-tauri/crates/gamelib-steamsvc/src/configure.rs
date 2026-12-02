//! The configure gate (Phase 90, STM-02, SC2): a port of `sidecar/steamCmConfigGate.ts`.
//!
//! The CM client spawns its session actor, and records the app folder the owed go-online restore reads, only
//! inside `steamcm_configure`. Until configure succeeds, a session acquire answers `client-not-ready` and the
//! restore answers "not owed". Configure at shell boot can still fail (`steamcm:wrap-host-missing`, a slow
//! start), and the old boot step sent it once and never retried, so one failure stranded every Refresh, depot
//! key and install for the rest of the app session (review 79 C2/WR-04). The gate is the fix, now in-process:
//!
//! - [`ConfigureGate::ensure`] shares ONE configure attempt between concurrent callers, remembers success, and
//!   forgets a failure, so the next session operation tries again;
//! - every attempt is bounded by [`CONFIGURE_BOUND`], so a configure that never answers cannot hold an operation
//!   (or a boot step) forever;
//! - sign-in flows, public store reads and the anonymous session do not need the actor, so they are not gated
//!   ([`needs_configure`]) and a slow configure never delays a sign-in.
//!
//! Retries happen on demand only: the crate starts no timer, task or handle (D-19). An attempt is a future the
//! callers drive: the shared in-flight attempt is a `Shared` future held in the gate's state, so whichever
//! caller polls it moves it, and an attempt whose first caller went away is picked up by the next one. The
//! TypeScript sent a gated op even after a failed configure and let Rust answer with its own refusal; here the
//! caller answers `client-not-ready` itself ([`ConfigureGate::admit`] is false), which is the same word.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_util::future::{BoxFuture, FutureExt, Shared};

use crate::ports::CmPort;

/// The longest one configure attempt may take. Configure is a quick, local call (it spawns the session actor);
/// anything slower is a failure to be retried by the next operation, not a wait.
pub const CONFIGURE_BOUND: Duration = Duration::from_secs(10);

/// Channel prefixes that never touch the session actor or the app folder.
const UNGATED_PREFIXES: [&str; 3] = ["steamcm_signin_", "steamcm_store_", "steamcm_anon_"];

/// `needsSteamCmConfigure`: true for a `steamcm_*` channel that needs a successful configure first. The sign-in,
/// store and anonymous channels pass straight through, and `steamcm_configure` itself is never gated.
pub fn needs_configure(op: &str) -> bool {
    op.starts_with("steamcm_")
        && op != "steamcm_configure"
        && !UNGATED_PREFIXES.iter().any(|prefix| op.starts_with(prefix))
}

type Attempt = Shared<BoxFuture<'static, bool>>;

#[derive(Default)]
struct State {
    configured: bool,
    next_id: u64,
    /// The attempt in flight, with the id that lets it clear only its own entry.
    inflight: Option<(u64, Attempt)>,
}

fn locked(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The gate over one CM port and the app folder to configure it with. Share one instance (an `Arc`): the shell's
/// boot step and every session operation go through it.
pub struct ConfigureGate {
    cm: Arc<dyn CmPort>,
    app_folder: String,
    state: Arc<Mutex<State>>,
}

impl ConfigureGate {
    pub fn new(cm: Arc<dyn CmPort>, app_folder: String) -> ConfigureGate {
        ConfigureGate {
            cm,
            app_folder,
            state: Arc::new(Mutex::new(State::default())),
        }
    }

    /// True once a configure has succeeded; false when this attempt failed or timed out. Never an error. A failed
    /// attempt is not cached: the next call starts a new one.
    pub async fn ensure(&self) -> bool {
        let attempt = {
            let mut st = locked(&self.state);
            if st.configured {
                return true;
            }
            match &st.inflight {
                Some((_, attempt)) => attempt.clone(),
                None => {
                    let id = st.next_id;
                    st.next_id += 1;
                    let attempt = self.start_attempt(id);
                    st.inflight = Some((id, attempt.clone()));
                    attempt
                }
            }
        };
        attempt.await
    }

    /// Whether `op` (a `steamcm_*` channel name) may be sent: an ungated op always, a gated one once configure
    /// has succeeded (waiting for a bounded attempt if none has).
    pub async fn admit(&self, op: &str) -> bool {
        if !needs_configure(op) {
            return true;
        }
        self.ensure().await
    }

    /// One bounded attempt. It clears the in-flight entry when it ends, whatever the outcome, and remembers only
    /// success.
    fn start_attempt(&self, id: u64) -> Attempt {
        let cm = Arc::clone(&self.cm);
        let state = Arc::clone(&self.state);
        let app_folder = self.app_folder.clone();
        let attempt: BoxFuture<'static, bool> = Box::pin(async move {
            let ok = matches!(
                tokio::time::timeout(CONFIGURE_BOUND, cm.configure(app_folder)).await,
                Ok(Ok(_))
            );
            if !ok {
                log::warn!("Steam: the CM configure did not succeed; the next session operation retries it");
            }
            let mut st = locked(&state);
            if st.inflight.as_ref().is_some_and(|(i, _)| *i == id) {
                st.inflight = None;
            }
            if ok {
                st.configured = true;
            }
            ok
        });
        attempt.shared()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_session_dependent_channels_are_gated() {
        for gated in [
            "steamcm_session_acquire",
            "steamcm_session_acquire_open",
            "steamcm_session_release",
            "steamcm_session_ensure_connected",
            "steamcm_session_status",
            "steamcm_licenses",
            "steamcm_redeem_key",
            "steamcm_refresh",
            "steamcm_wrap_restore_if_owed",
        ] {
            assert!(needs_configure(gated), "{gated}");
        }
        for free in [
            "steamcm_configure",
            "steamcm_signin_qr_start",
            "steamcm_signin_credentials_start",
            "steamcm_signin_status",
            "steamcm_store_app_details",
            "steamcm_anon_close",
            "steamcm_anon_product_info",
            "not_a_steamcm_channel",
            "keyring_get",
        ] {
            assert!(!needs_configure(free), "{free}");
        }
    }
}
