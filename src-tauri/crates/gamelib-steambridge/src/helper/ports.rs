//! The seams the native helper runs over (Phase 96-02, D-02, D-03).
//!
//! The TypeScript helper code reached the world through `node:child_process`, `net`, timers, the pinned-dylib
//! resolver, `loginusers.vdf`, the library and the notice sequence. In Rust none of those is a call into TS:
//! each effect sits behind a port the shell fills at boot with no I/O, and a golden replay fills with a scripted
//! recording. The spawn rule of the Rust shutdown convention is honoured by design: [`HelperSpawner`] is a port,
//! and its production impl (96-04) spawns through `gamelib-proc`.
//!
//! Secret hygiene (T-28-04): an `Err` is a fixed word, never a path or a message, and neither [`HelperCtx`] nor
//! anything that holds a secret derives `Debug`. Plain value types (`ProbeResult`, `Slept`, `SteamWaitSchedule`,
//! `HelperExit`) do, for test asserts.

use std::path::PathBuf;
use std::sync::Arc;

use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::ports::{Frontend, HelperRun, Opener};
use tokio_util::sync::CancellationToken;

use super::registry::Registry;

/// How a spawn is to be run. The `env` holds the additions only: the inherited environment stays, as
/// `helperSpawn.ts` keeps the real ambient env.
#[derive(Clone)]
pub struct SpawnRequest {
    /// The helper binary.
    pub program: PathBuf,
    /// Its argv (the app id and, when pinned, the dylib path).
    pub argv: Vec<String>,
    /// Its working directory.
    pub cwd: PathBuf,
    /// Env additions (the per-spawn secret rides here, never argv).
    pub env: Vec<(String, String)>,
    /// A fixed label for the process table and the logs.
    pub label: &'static str,
}

/// How a spawned helper ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelperExit {
    /// The exit code, `None` when a signal ended it.
    pub code: Option<i32>,
    /// The signal that ended it, if any.
    pub signal: Option<i32>,
}

/// Receives each raw chunk of the helper's output text, per pipe, as it arrives.
pub type OnLine = Box<dyn FnMut(Pipe, &str) + Send>;

/// Runs once when the helper child is gone.
pub type OnExit = Box<dyn FnOnce(HelperExit) + Send>;

/// Starts the long-lived helper child (`SpawnClass::Helper`, 96-04) and streams its lines.
pub trait HelperSpawner: Send + Sync + 'static {
    /// Starts the child. `on_line` receives each raw chunk of text per pipe as it arrives; `on_exit` runs once
    /// when the child is gone; `stop` ends the child when it fires. `Err` is a fixed word.
    fn spawn(
        &self,
        req: SpawnRequest,
        on_line: OnLine,
        on_exit: OnExit,
        stop: CancellationToken,
    ) -> Result<(), &'static str>;
}

/// What the readiness probe saw on the helper's loopback port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProbeResult {
    /// CONTROL HEALTH answered ok.
    pub health_ok: bool,
    /// CONTROL HELLO with the secret was accepted.
    pub auth_ok: bool,
    /// CONTROL WHOAMI answered ok with a SteamID64.
    pub whoami_ok: bool,
    /// WHOAMI refused with the accessor-missing reason.
    pub accessor_missing: bool,
    /// WHOAMI refused with the not-signed-in reason.
    pub not_signed_in: bool,
    /// WHOAMI refused with the not-logged-on reason.
    pub not_logged_on: bool,
    /// WHOAMI did not answer within its bound.
    pub whoami_timed_out: bool,
}

/// The readiness probe: one HEALTH, HELLO and WHOAMI round over the loopback socket.
pub trait HelperProbe: Send + Sync + 'static {
    /// Probes `127.0.0.1:port` with `secret`. Never fails: every refusal is a field of the result.
    fn probe(&self, port: u16, secret: &str) -> ProbeResult;
}

/// How a [`HelperClock::sleep`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slept {
    /// The full time passed.
    Done,
    /// Shutdown began first.
    ShuttingDown,
}

/// Every wait in the helper goes through here, so a golden replay runs on virtual time and a real sleep
/// observes shutdown.
pub trait HelperClock: Send + Sync + 'static {
    /// A monotonic reading in milliseconds: only the difference of two readings means anything, so a wait budget
    /// cannot be stretched or cut short by a wall-clock step.
    fn now_ms(&self) -> u64;
    /// Waits `ms` milliseconds, or less when shutdown begins.
    fn sleep(&self, ms: u64) -> Slept;
}

/// Resolves the pinned `libsteam_api.dylib` the helper is handed on argv.
pub trait SteamApiPin: Send + Sync + 'static {
    /// The pinned path, bounded by the impl. `None` is UNPINNED: the helper loads the Steam client's own copy.
    fn resolve(&self) -> Option<PathBuf>;
}

/// The user's offline-mode choice, read from `loginusers.vdf`.
pub trait OfflineChoice: Send + Sync + 'static {
    /// `WantsOfflineMode` for the signed-in account; `None` when it cannot be read.
    fn wants_offline_mode(&self) -> Option<bool>;
}

/// The owner's library, as the helper reads it.
pub trait HelperLibrary: Send + Sync + 'static {
    /// The library entry's title, `None` when there is no entry or no title.
    fn title(&self, app_id: &str) -> Option<String>;
}

/// The notice sequence number the toast stack orders by (`noticeSeq.ts`).
pub trait NoticeSeq: Send + Sync + 'static {
    /// The next number. Never fails: the impl owns the fallback.
    fn next(&self) -> f64;
}

/// How long a launch keeps waiting for Steam to start or sign in, and the gap between respawns (60 s: a cold
/// Mac Steam launch plus update check plus auto sign-in is tens of seconds; each failing attempt is a
/// sub-second fast-fail spawn, so 3 s caps the loop at about 20 spawns).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SteamWaitSchedule {
    /// The whole wait.
    pub budget_ms: u64,
    /// The gap between respawns.
    pub interval_ms: u64,
}

impl SteamWaitSchedule {
    /// The production schedule (`DEFAULT_STEAM_WAIT_SCHEDULE`).
    pub const DEFAULT: SteamWaitSchedule = SteamWaitSchedule {
        budget_ms: 60_000,
        interval_ms: 3_000,
    };
}

/// Everything the helper's spawn, readiness, guard and registry run against. It derives no
/// formatting trait (T-28-04): the ports are not for a log line.
#[derive(Clone)]
pub struct HelperCtx {
    /// Starts the helper child.
    pub spawner: Arc<dyn HelperSpawner>,
    /// The readiness probe.
    pub probe: Arc<dyn HelperProbe>,
    /// Time.
    pub clock: Arc<dyn HelperClock>,
    /// The pinned dylib resolver.
    pub pin: Arc<dyn SteamApiPin>,
    /// The offline-mode choice.
    pub offline: Arc<dyn OfflineChoice>,
    /// The owner's library.
    pub library: Arc<dyn HelperLibrary>,
    /// The notice sequence.
    pub notice_seq: Arc<dyn NoticeSeq>,
    /// The frontend and the app-runtime bus (the steaminstall port, not a second copy).
    pub frontend: Arc<dyn Frontend>,
    /// The OS URL opener (the steaminstall port).
    pub opener: Arc<dyn Opener>,
    /// The bundled helper runner (the steaminstall port).
    pub helper_run: Arc<dyn HelperRun>,
    /// The packaged helper binary, `None` when this build has none.
    pub helper_path: Option<PathBuf>,
    /// The state root the helper's files live under.
    pub state_root: PathBuf,
    /// The platform word (`darwin`, `linux`, `win32`): a runtime gate, never a `cfg` hole.
    pub platform: &'static str,
    /// Whether the other-session check is on (read at the call).
    pub other_session_check_enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The Steam wait schedule.
    pub steam_wait: SteamWaitSchedule,
    /// The app's shutdown token.
    pub shutdown: Shutdown,
    /// The one per-boot registry of running helpers, one entry per appId (D-51-01, D-51-03). The TypeScript
    /// registry is boot-owned the same way.
    pub registry: Arc<Registry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_steam_wait_is_sixty_seconds_by_three() {
        assert_eq!(
            SteamWaitSchedule::DEFAULT,
            SteamWaitSchedule {
                budget_ms: 60_000,
                interval_ms: 3_000
            }
        );
    }

    #[test]
    fn a_probe_result_defaults_to_nothing_seen() {
        let r = ProbeResult::default();
        assert!(!(r.health_ok || r.auth_ok || r.whoami_ok || r.whoami_timed_out));
        assert!(!(r.accessor_missing || r.not_signed_in || r.not_logged_on));
    }
}
