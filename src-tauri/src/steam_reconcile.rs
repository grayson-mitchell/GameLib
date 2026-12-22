//! The Steam install-state reconcile in the shell (98.2-17, ROADMAP 98.2 SC2): library state follows the disk without
//! the sidecar. `gamelib_app::install_reconcile` over the production Rust ops, and the window-focus entry the shell's
//! `Focused(true)` listener calls.
//!
//! One pass at a time: a focus that arrives while one runs is dropped, and the next focus tries again. Each pass holds a
//! `steam-focus-reconcile` registrant until it returns, starts none once exit has begun and checks no further app after
//! it. The owner's reconcile has its own bound and watches the same token; the Mach-O probe is a bounded helper run.
//!
//! Exit contract: no timer, no task, nothing at boot. Logging: fixed words, counts and appIds, never a path or title.

use super::*;

use gamelib_app::install_reconcile::{refresh_install_state, InstallReconcilePort, Level, Line};
use gamelib_core::shutdown::{global, Shutdown};
use gamelib_log::Prefix;
use gamelib_steamlib::dispatch::facade;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamsvc::ports::OwnerPort;
use gamelib_steamsvc::refresh::{reconcile_inputs, ReconcileKind};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};

/// The registrant one focus pass holds.
const REGISTRANT: &str = "steam-focus-reconcile";

/// Whether a focus pass is running.
static FOCUS_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// The pass's ports over the shell's own bodies: the library owner, the steampoll ops and the `steamlib_mac_arch` op.
struct ProdPorts;

impl InstallReconcilePort for ProdPorts {
    fn reconcile(&self) -> Result<Vec<String>, String> {
        // The owner's pass blocks on its runtime, so it cannot run from inside one.
        if tokio::runtime::Handle::try_current().is_ok() {
            return Err("steamlib_reconcile:wrong-thread".to_string());
        }
        let owner = facade::current().ok_or_else(|| "steamlib_reconcile:no-owner".to_string())?;
        let roots = steam_refresh_facts::refresh_roots_now()?;
        let inputs = reconcile_inputs(
            ReconcileKind::Focus,
            &roots,
            &steam_refresh_facts::in_flight_now(),
            || OwnerPort::game_ids(&owner),
            owner.host_platform() == HostPlatform::Mac,
        );
        let handle = owner.runtime_handle();
        let mut flipped = Vec::new();
        for input in inputs {
            flipped.extend(handle.block_on(owner.reconcile(input)).flipped_native);
        }
        Ok(flipped)
    }

    fn install_polls(&self) -> Result<Vec<String>, String> {
        let status = steampoll_dispatch::rpc_steampoll_status(&[])?;
        Ok(steamsvc_dispatch::active_install_ids(&status)
            .into_iter()
            .collect())
    }

    fn install_path(&self, app_id: &str) -> Option<String> {
        let games = facade::current()?.snapshot().games;
        games
            .iter()
            .find(|game| gamelib_steamlib::entry::app_id_of(game) == Some(app_id))?
            .get("install")?
            .get("install_path")?
            .as_str()
            .map(str::to_string)
    }

    fn mac_arch_needed(&self, app_id: &str) -> Result<bool, String> {
        let reply = gamelib_steamlib::dispatch::dispatch(
            "steamlib_mac_arch",
            &[json!({ "appId": app_id, "op": "check", "source": "native" })],
        )?;
        Ok(reply["needed"] == true)
    }

    fn mac_arch_verdict(&self, install_path: &str) -> Result<Option<String>, String> {
        let reply = gamelib_steampoll::dispatch(
            "steampoll_mac_arch_verdict",
            &[json!({ "installPath": install_path })],
        )?;
        Ok(reply.as_str().map(str::to_string))
    }

    fn apply_verdict(&self, app_id: &str, verdict: &str) -> Result<(), String> {
        gamelib_steamlib::dispatch::dispatch(
            "steamlib_mac_arch",
            &[json!({ "appId": app_id, "op": "verdict", "verdict": verdict })],
        )
        .map(|_| ())
    }

    fn stopping(&self) -> bool {
        global().token().is_cancelled()
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            Level::Info => gamelib_log::Level::Info,
            Level::Warning => gamelib_log::Level::Warning,
        };
        let text = match &line.error {
            Some(error) => format!("{} {error}", line.message),
            None => line.message.clone(),
        };
        gamelib_log::log(Prefix::Steam, level, &text);
    }
}

/// One install-state reconcile and its arch check, now (the TypeScript's `refreshInstallState`). Blocks until both are
/// done and never fails: a refusal is logged and the next focus tries again. Call it from a plain thread, never from a
/// runtime's.
pub(crate) fn refresh_install_state_in_process() {
    refresh_install_state(cfg!(target_os = "macos"), &ProdPorts);
}

/// Lets the next focus pass start, however this one ends.
struct Flight<'a>(&'a AtomicBool);

impl Drop for Flight<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Runs `run` as the one focus pass, holding the registrant. Nothing runs while another pass is in flight or once exit
/// has begun.
fn focus_with(in_flight: &AtomicBool, shutdown: &Shutdown, run: impl FnOnce()) {
    if in_flight.swap(true, Ordering::SeqCst) {
        return;
    }
    let _flight = Flight(in_flight);
    let _registrant = shutdown.register(REGISTRANT);
    if shutdown.token().is_cancelled() {
        return;
    }
    run();
}

/// The main window gained focus. Blocking: the listener calls it on its own thread.
pub(crate) fn on_window_focused() {
    focus_with(&FOCUS_IN_FLIGHT, global(), refresh_install_state_in_process);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A second focus while a pass runs starts nothing; one after it ends starts the next.
    #[test]
    fn a_focus_during_a_pass_is_dropped() {
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        let runs = std::sync::atomic::AtomicUsize::new(0);
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (finish_tx, finish_rx) = mpsc::channel::<()>();

        thread::scope(|scope| {
            let (flight, gate, count, started) = (&in_flight, &shutdown, &runs, started_tx);
            scope.spawn(move || {
                // A channel's receiver is not `Sync`: it moves into the thread.
                let finish_rx = finish_rx;
                focus_with(flight, gate, || {
                    count.fetch_add(1, Ordering::SeqCst);
                    started.send(()).unwrap();
                    finish_rx.recv_timeout(Duration::from_secs(30)).unwrap();
                });
            });
            started_rx.recv_timeout(Duration::from_secs(30)).unwrap();

            focus_with(&in_flight, &shutdown, || {
                runs.fetch_add(1, Ordering::SeqCst);
            });
            assert_eq!(runs.load(Ordering::SeqCst), 1);
            finish_tx.send(()).unwrap();
        });

        focus_with(&in_flight, &shutdown, || {
            runs.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    /// The registrant is held for exactly as long as the pass runs.
    #[test]
    fn a_pass_holds_the_registrant_until_it_returns() {
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        let mut held = Vec::new();

        // `drain` also cancels the token, which the running pass has already passed.
        focus_with(&in_flight, &shutdown, || {
            held = shutdown.drain(Duration::ZERO);
        });

        assert_eq!(held, vec![REGISTRANT]);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// Once exit has begun no pass starts, and the flag is released.
    #[test]
    fn no_pass_starts_once_exit_has_begun() {
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        shutdown.token().cancel();

        let mut ran = false;
        focus_with(&in_flight, &shutdown, || ran = true);

        assert!(!ran);
        assert!(!in_flight.load(Ordering::SeqCst));
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }
}
