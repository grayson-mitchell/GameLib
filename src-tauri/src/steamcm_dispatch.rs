//! Handlers for the `steamcm_*` rustInvoke channels (Phase 79 plan 16). Each validates through
//! its generated Args struct, then passes straight to the Tauri-free `gamelib-steamcm` crate.
//! T-28-04: nothing here formats a token, password, guard code, key, request code or argument
//! into a log line. Handlers run on the `rustInvoke` worker thread (never a tokio thread), so the
//! crate's sync facade (which blocks on its own runtime) is legal to call.

use super::*;
use gamelib_steamcm::wrap::WrapHost;
use std::time::Duration;

/// Bound for the EOF and exit shutdowns (cancel flows, close anon, pay owed goonline, log off).
const STEAMCM_SHUTDOWN_BOUND: Duration = Duration::from_secs(5);

pub(crate) fn rpc_steamcm_anon_product_info(args: &[Value]) -> Result<Value, String> {
    SteamcmAnonProductInfoArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_anon_product_info", args)
}

pub(crate) fn rpc_steamcm_content_servers(args: &[Value]) -> Result<Value, String> {
    SteamcmContentServersArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_content_servers", args)
}

pub(crate) fn rpc_steamcm_depot_key(args: &[Value]) -> Result<Value, String> {
    SteamcmDepotKeyArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_depot_key", args)
}

pub(crate) fn rpc_steamcm_manifest_request_code(args: &[Value]) -> Result<Value, String> {
    SteamcmManifestRequestCodeArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_manifest_request_code", args)
}

pub(crate) fn rpc_steamcm_product_info(args: &[Value]) -> Result<Value, String> {
    SteamcmProductInfoArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_product_info", args)
}

pub(crate) fn rpc_steamcm_session_release(args: &[Value]) -> Result<Value, String> {
    SteamcmSessionReleaseArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_session_release", args)
}

pub(crate) fn rpc_steamcm_store_appdetails(args: &[Value]) -> Result<Value, String> {
    SteamcmStoreAppdetailsArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_store_appdetails", args)
}

pub(crate) fn rpc_steamcm_store_enrich(args: &[Value]) -> Result<Value, String> {
    SteamcmStoreEnrichArgs::from_args(args)?;
    gamelib_steamcm::dispatch("steamcm_store_enrich", args)
}

/// The production wrap host: opens only the two const steam:// URLs, probes Steam and process
/// liveness natively, and reports the real local UTC offset (the late-logoff and "Logged On"
/// fallback checks compare local-time connection_log stamps).
pub(crate) struct ShellWrapHost {
    /// Issues the open (production: `tauri-plugin-opener`, which returns once `open` is spawned).
    opener: Arc<dyn Fn(&'static str) -> Result<(), String> + Send + Sync>,
    /// How long `open_steam_url` waits for `opener` before reporting the open as not issued.
    open_bound: Duration,
}

/// B/WR-02: bound for one steam:// open. The Shutdown restore clears the owed record as soon as
/// `open_steam_url` returns true, so true must mean the open was issued, not merely queued.
const STEAM_URL_OPEN_BOUND: Duration = Duration::from_secs(2);

impl ShellWrapHost {
    fn new(app: &AppHandle) -> Self {
        let app = app.clone();
        Self {
            opener: Arc::new(move |url| {
                app.opener()
                    .open_url(url, None::<&str>)
                    .map_err(|e| e.to_string())
            }),
            open_bound: STEAM_URL_OPEN_BOUND,
        }
    }
}

impl WrapHost for ShellWrapHost {
    fn open_steam_url(&self, url: &'static str) -> bool {
        use gamelib_steamcm::wrap::{STEAM_GO_OFFLINE_URL, STEAM_GO_ONLINE_URL};
        if url != STEAM_GO_OFFLINE_URL && url != STEAM_GO_ONLINE_URL {
            return false;
        }
        if open_external_scheme_check(url).is_err() {
            return false;
        }
        // Worker thread: `open_url` can block behind an OS dialog (see sidecar.rs, D-UAT-19), so
        // the wait is bounded. A late or failed open reports false, which keeps the owed record
        // (`KeptProbeFailed`) for the next boot's confirmed restore instead of clearing it.
        let opener = self.opener.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let issued = match opener(url) {
                Ok(()) => true,
                Err(e) => {
                    shell_eprintln!("[shell] steamcm wrap open failed: {e}");
                    false
                }
            };
            let _ = tx.send(issued);
        });
        rx.recv_timeout(self.open_bound).unwrap_or(false)
    }

    fn steam_running(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("pgrep")
                .args(["-x", "steam_osx"])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .is_ok_and(|o| o.status.success())
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    fn connection_log_path(&self) -> std::path::PathBuf {
        // B/IN-04: never CWD-relative when HOME is unset.
        gamelib_steamcm::wrap::default_connection_log_path()
    }

    fn pid_alive(&self, pid: u32) -> bool {
        #[cfg(unix)]
        {
            let Ok(pid) = i32::try_from(pid) else {
                return false;
            };
            if pid <= 0 {
                return false;
            }
            // SAFETY: signal 0 only checks existence/permission; it delivers nothing.
            unsafe { libc::kill(pid, 0) == 0 }
        }
        #[cfg(not(unix))]
        {
            let _ = pid;
            false
        }
    }

    fn system_boot_unix_ms(&self) -> Option<i64> {
        #[cfg(target_os = "macos")]
        {
            let mut tv = libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            };
            let mut len = std::mem::size_of::<libc::timeval>();
            // SAFETY: `tv`/`len` describe a valid timeval buffer for kern.boottime.
            let rc = unsafe {
                libc::sysctlbyname(
                    c"kern.boottime".as_ptr(),
                    (&raw mut tv).cast(),
                    &raw mut len,
                    std::ptr::null_mut(),
                    0,
                )
            };
            (rc == 0).then(|| tv.tv_sec * 1000 + i64::from(tv.tv_usec) / 1000)
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }

    fn local_utc_offset_secs(&self, unix_secs: i64) -> i64 {
        #[cfg(unix)]
        {
            let t: libc::time_t = unix_secs as libc::time_t;
            // SAFETY: localtime_r writes only into the zeroed `tm` we own.
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            let p = unsafe { libc::localtime_r(&t, &mut tm) };
            if p.is_null() {
                0
            } else {
                tm.tm_gmtoff
            }
        }
        #[cfg(not(unix))]
        {
            let _ = unix_secs;
            0
        }
    }
}

/// The steamcm crate's diagnostic sink: the same `[shell] <message>` stderr echo as `shell_log`, but
/// the `gamelib.log` line carries the `Steam` prefix (the crate's lines are Steam session events,
/// not shell events) and the level `shell_log_level` reads from the text.
fn steamcm_diag(message: &str) {
    shell_eprintln!("[shell] {message}");
    gamelib_log::log(
        gamelib_log::Prefix::Steam,
        shell_log_level(message),
        message,
    );
}

/// Installs the production wrap host and routes crate diagnostics to the Steam log lines. Must run
/// before any acquire; on macOS `steamcm_configure` fails without a host.
pub(crate) fn install_steamcm_host(app: &AppHandle) {
    gamelib_steamcm::error::set_diag_sink(steamcm_diag);
    gamelib_steamcm::facade::set_wrap_host(Arc::new(ShellWrapHost::new(app)));
}

/// Runs the shutdown within `bound`, logs its outcome, and reports whether it timed out.
fn steamcm_shutdown(context: &str, bound: Duration) -> bool {
    let result = gamelib_steamcm::facade::shutdown_all(bound);
    shell_eprintln!("{}", steamcm_shutdown_line(context, &result));
    matches!(
        result,
        Ok(gamelib_steamcm::session::RestoreOutcome::TimedOut)
    )
}

/// Outcome name or refusal code only, never any session detail (T-28-04). B/IN-03: a refused
/// shutdown (nothing ran) reads `Refused`, never `TimedOut`, which means a slow Steam.
fn steamcm_shutdown_line(
    context: &str,
    result: &Result<gamelib_steamcm::session::RestoreOutcome, String>,
) -> String {
    match result {
        Ok(outcome) => format!("[shell] steamcm shutdown ({context}): {outcome:?}"),
        Err(e) => format!("[shell] steamcm shutdown ({context}): Refused ({e})"),
    }
}

/// Sidecar stdout EOF: no consumer remains for any lease, so drop them all and pay any owed goonline.
pub(crate) fn on_sidecar_eof_drop_steamcm() {
    steamcm_shutdown("sidecar eof", STEAMCM_SHUTDOWN_BOUND);
}

/// `RunEvent::Exit`: pays any owed goonline and logs off before the sidecar dies (Pitfall 1, D-03).
/// `bound` is the exit drain budget (D-12); returns `true` when the restore did not confirm in it.
pub(crate) fn steamcm_exit_shutdown(bound: Duration) -> bool {
    steamcm_shutdown("exit", bound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn eof_and_exit_hooks_return_within_bound_when_unconfigured() {
        let start = Instant::now();
        on_sidecar_eof_drop_steamcm();
        let exit_bound = Duration::from_millis(3_500);
        assert!(!steamcm_exit_shutdown(exit_bound));
        assert!(start.elapsed() < STEAMCM_SHUTDOWN_BOUND + exit_bound);
    }

    #[test]
    fn a_refused_shutdown_is_logged_as_refused_not_timed_out() {
        use gamelib_steamcm::session::RestoreOutcome;
        let refused = steamcm_shutdown_line("exit", &Err("steamcm:nested-runtime".into()));
        assert_eq!(
            refused,
            "[shell] steamcm shutdown (exit): Refused (steamcm:nested-runtime)"
        );
        assert!(!refused.contains("TimedOut"));
        assert_eq!(
            steamcm_shutdown_line("exit", &Ok(RestoreOutcome::TimedOut)),
            "[shell] steamcm shutdown (exit): TimedOut"
        );
    }

    /// B/IN-01: a `{:?}` on a secret-bearing args struct must never print the secret (T-28-04). The Steam
    /// token-bearing channels are retired (P-11, 90-19; the `steamsvc_*` Args carry no token), so the keyring set
    /// args are the one secret-bearing struct left in the contract.
    #[test]
    fn secret_bearing_args_debug_redacts_the_secret() {
        use serde_json::json;
        const SECRET: &str = "S3CRET-must-not-print";
        let dump = format!(
            "{:?}",
            KeyringSetArgs::from_args(&[json!(SECRET), json!("slot-a")]).unwrap()
        );
        assert!(!dump.contains(SECRET), "secret printed: {dump}");
        assert!(dump.contains("<redacted>"), "{dump}");
        // Non-secret fields still print, so the Debug stays useful.
        assert!(dump.contains("slot-a"), "{dump}");
    }

    /// P-11: no steamcm channel's args carry a Steam refresh token.
    #[test]
    fn no_steamcm_args_struct_carries_a_refresh_token() {
        let contract = include_str!("ipc_contract.rs");
        assert!(
            !contract.contains("refresh_token"),
            "an args struct in the generated contract names a refresh token"
        );
    }

    fn host_with(
        open_bound: Duration,
        opener: impl Fn(&'static str) -> Result<(), String> + Send + Sync + 'static,
    ) -> ShellWrapHost {
        ShellWrapHost {
            opener: Arc::new(opener),
            open_bound,
        }
    }

    /// B/WR-02: true must mean the open was issued; the Shutdown restore clears `owed` on it.
    #[test]
    fn open_steam_url_reports_true_only_after_the_open_was_issued() {
        use gamelib_steamcm::wrap::STEAM_GO_ONLINE_URL;
        use std::sync::atomic::{AtomicBool, Ordering};
        let issued = Arc::new(AtomicBool::new(false));
        let flag = issued.clone();
        let host = host_with(Duration::from_secs(2), move |_| {
            std::thread::sleep(Duration::from_millis(100));
            flag.store(true, Ordering::SeqCst);
            Ok(())
        });
        assert!(host.open_steam_url(STEAM_GO_ONLINE_URL));
        assert!(
            issued.load(Ordering::SeqCst),
            "reported true before the opener ran"
        );
    }

    #[test]
    fn open_steam_url_reports_false_when_the_open_fails() {
        use gamelib_steamcm::wrap::STEAM_GO_ONLINE_URL;
        let host = host_with(Duration::from_secs(2), |_| Err("no handler".into()));
        assert!(!host.open_steam_url(STEAM_GO_ONLINE_URL));
    }

    #[test]
    fn open_steam_url_reports_false_when_the_open_outlasts_the_bound() {
        use gamelib_steamcm::wrap::STEAM_GO_ONLINE_URL;
        let host = host_with(Duration::from_millis(100), |_| {
            std::thread::sleep(Duration::from_secs(1));
            Ok(())
        });
        let start = Instant::now();
        assert!(!host.open_steam_url(STEAM_GO_ONLINE_URL));
        assert!(start.elapsed() < Duration::from_millis(900));
    }

    #[test]
    fn open_steam_url_refuses_any_other_url_without_calling_the_opener() {
        let host = host_with(Duration::from_secs(2), |_| panic!("opener called"));
        assert!(!host.open_steam_url("steam://rungameid/440"));
    }
}
