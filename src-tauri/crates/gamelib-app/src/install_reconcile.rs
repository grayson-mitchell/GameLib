//! The focus reconcile (98.2-17): one install-state pass, then on macOS the 32-bit check for each native install the pass
//! found, over ports. It is the TypeScript's `refreshInstallState` (`library/installReconcile.ts`) and the arch check it
//! started (`library/macArch.ts`), pinned to `tests/fixtures/golden/install_reconcile/`.
//!
//! The pass never fails: every refusal is logged and the next focus tries again. A failed reconcile says nothing about
//! what is installed, and an unreadable poll status skips the whole arch check (an app being polled runs the same check
//! on its own `installed` tick, so it must not be checked twice). The TypeScript started each app's check without
//! awaiting it; here they run one after another, in the order the pass named them.

/// How a logged line is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
}

/// One line the pass logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    pub message: String,
    /// The fixed error of the call that failed, when the line carries one.
    pub error: Option<String>,
}

/// What the pass calls. Every `Err` is a fixed error code, never a value from a reply.
pub trait InstallReconcilePort {
    /// `steamlib_reconcile` in focus mode: the appIds whose native install the pass just found on a Mac.
    fn reconcile(&self) -> Result<Vec<String>, String>;
    /// `steampoll_status`: the appIds with an install poll running.
    fn install_polls(&self) -> Result<Vec<String>, String>;
    /// The install path of the library entry of `app_id`, `None` when it has none.
    fn install_path(&self, app_id: &str) -> Option<String>;
    /// `steamlib_mac_arch { op: "check", source: "native" }`: whether a Mach-O probe is worth running.
    fn mac_arch_needed(&self, app_id: &str) -> Result<bool, String>;
    /// `steampoll_mac_arch_verdict { installPath }`: `"32"`, `"64"`, or `None` when the probe cannot tell.
    fn mac_arch_verdict(&self, install_path: &str) -> Result<Option<String>, String>;
    /// `steamlib_mac_arch { op: "verdict" }`: the owner persists the verdict and reports the 32-bit case.
    fn apply_verdict(&self, app_id: &str, verdict: &str) -> Result<(), String>;
    /// Whether exit has begun: no further app is checked then.
    fn stopping(&self) -> bool;
    fn log(&self, line: &Line);
}

fn warn(port: &impl InstallReconcilePort, message: String, error: Option<String>) {
    port.log(&Line {
        level: Level::Warning,
        message,
        error,
    });
}

/// One focus reconcile: the pass, then the arch check for what it found (`is_mac` only).
pub fn refresh_install_state(is_mac: bool, port: &impl InstallReconcilePort) {
    match port.reconcile() {
        Ok(flipped) => verify_flipped_native(is_mac, &flipped, port),
        Err(error) => warn(
            port,
            "Steam: install-state reconcile (focus) failed:".to_string(),
            Some(error),
        ),
    }
}

/// `verifyFlippedNative`: the arch check for the native installs the pass found, skipping each app with an install poll
/// running or with no install path.
fn verify_flipped_native(is_mac: bool, app_ids: &[String], port: &impl InstallReconcilePort) {
    if !is_mac || app_ids.is_empty() {
        return;
    }
    let polled = match port.install_polls() {
        Ok(polled) => polled,
        Err(error) => {
            warn(
                port,
                "Steam: install poll status read failed; skipping the arch check:".to_string(),
                Some(error),
            );
            return;
        }
    };
    for app_id in app_ids {
        if port.stopping() {
            return;
        }
        if polled.contains(app_id) {
            continue;
        }
        let Some(path) = port.install_path(app_id).filter(|path| !path.is_empty()) else {
            continue;
        };
        if verify_mac_arch(app_id, &path, port).is_err() {
            // The TypeScript logged the error's class alone (T-89-34): no detail of the failure.
            warn(
                port,
                format!("Steam: verifyMacArchGroundTruth failed for appId {app_id} (Error)"),
                None,
            );
        }
    }
}

/// `verifyMacArchGroundTruth` for a native install: the owner's gate, the Mach-O probe, then the owner's write. A probe
/// that fails or cannot tell leaves the entry as it is.
fn verify_mac_arch(
    app_id: &str,
    install_path: &str,
    port: &impl InstallReconcilePort,
) -> Result<(), String> {
    if !port.mac_arch_needed(app_id)? {
        return Ok(());
    }
    let verdict = port
        .mac_arch_verdict(install_path)
        .unwrap_or(None)
        .filter(|verdict| verdict == "32" || verdict == "64");
    match verdict {
        Some(verdict) => port.apply_verdict(app_id, &verdict),
        None => {
            port.log(&Line {
                level: Level::Info,
                message: format!(
                    "Steam: verifyMacArchGroundTruth inconclusive for appId {app_id} — leaving mac_arch unchanged"
                ),
                error: None,
            });
            Ok(())
        }
    }
}
