//! The helper readiness machine (`ensureBridgeHelperReady` twin, D-02, SC1) and the launch composition that
//! wraps it (`ensureLaunchHelperReady` twin).
//!
//! [`ensure_ready`] follows `helperProcess.ts` arm for arm: the digits check; the InitFlat-failed stop of a
//! dead entry; the pinned dylib resolved at most once per call and only when a spawn will really happen; the
//! other-session guard before every real-AppID spawn that does not reuse a live entry; the reused identity-only
//! (480) restart; the bounded Steam wait (Steam started once when it is not running, a fresh helper every
//! interval, the budget checked before every spawn); then the unreachable, ready, accessor-missing,
//! identity-only and 480-fallback arms with the TS log texts and the TS `steamBridgeSetupRequired` frames.
//!
//! Every wait goes through [`HelperClock`](super::ports::HelperClock) (no wall-clock condvar and no thread
//! sleep), so a golden replay runs on virtual time and a [`Slept::ShuttingDown`] ends the call with
//! [`ReadyError::ShuttingDown`] before another helper is spawned. Waiting for a LISTEN or READY line is a poll in
//! small clock slices, because the lines arrive on the spawner's own task.
//!
//! The helper's `SteamAPI_InitFlat` registers "playing" with Mac Steam, and while another session of the
//! account is playing Steam signs one session out. So the guard is asked before every real-AppID spawn, and
//! never before a reused live entry or the 480 fallback (which follows a full helper that was just checked).
//!
//! The Steam Cloud download (261230-vn4) is asked at the same places, after the guard passes: before every
//! real-AppID spawn that does not reuse a live entry, and at no other time. Only a download that finished spawns the
//! helper with `--cloud ready`; every other answer spawns it without, and never stops the launch.
//!
//! A new call never inherits a download: a live entry spawned with `--cloud ready` is reused only while its game is
//! provably still running ([`EnsureOptions::game_running`]). Otherwise the player may have played elsewhere since,
//! so the helper is stopped, waited for, and replaced after a fresh guard and download.
//!
//! Secret hygiene (T-28-04): no log line here names the secret, a path or the pinned dylib, and a non-numeric
//! appId is answered without echoing it (the TS logged it, a deliberate delta). The [`EnsureAnswer`] carries
//! the secret of the probed entry by design (WR-03: the caller hands it to the launch); it derives no
//! formatting trait.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::cloud_sync::{sync_before_launch, CloudOff, CloudVerdict, STALE_GUARD_MS};
use super::lines::{classify_init_flat_error, InitFlatCause, InitOutcome};
use super::ports::{HelperCtx, ProbeResult, Slept, SteamWaitSchedule};
use super::registry::{Entry, StopStamp};
use super::spawn::{ensure_spawned_for, is_valid_app_id, SpawnError};
use super::wait_notice::WaitNotice;

/// The LISTEN wait: six polls of 250 ms (`POLL_ATTEMPTS * POLL_INTERVAL_MS`).
const PORT_WAIT_BUDGET_MS: u64 = 6 * 250;

/// The wait for the READY line after LISTEN (`INIT_WAIT_BUDGET_MS`): sized for a cold Steam IPC connect or a
/// Steam mid-update, bounded so a wedged init is an observable outcome and never a hang.
const INIT_WAIT_BUDGET_MS: u64 = 20_000;

/// How many HEALTH/HELLO/WHOAMI rounds the probe makes, and the gap before each (`POLL_ATTEMPTS`,
/// `POLL_INTERVAL_MS`).
const POLL_ATTEMPTS: u32 = 6;
const POLL_INTERVAL_MS: u64 = 250;

/// How often the wait for a LISTEN or READY line looks at the entry again.
const LINE_POLL_SLICE_MS: u64 = 25;

/// A download that took this long and did not end ready is not waited for again by the same call: the Steam hold
/// respawns about twenty times, and a download that hangs must not be paid for on each one.
const SLOW_SYNC_MS: u64 = 10_000;

/// How long a stopped helper is waited for before the download that would replace its session. `gamelib-proc` kills
/// it at once, so this is only reached by a child that cannot be ended.
const EXIT_WAIT_MS: u64 = 5_000;

/// The URL that asks Mac Steam to open: a fixed constant (T-aue-03).
const STEAM_OPEN_URL: &str = "steam://open/main";

/// What `ensure_ready` answers, as the TS status words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyStatus {
    /// The full-AppID helper is ready.
    Ready,
    /// The helper is up but initialised against no live Steam session.
    NotInited,
    /// InitFlat worked but the helper could not resolve SteamUser: the bridge needs an update.
    SteamClientUpdated,
    /// No LISTEN port, no answer within the poll budget, or a refused HELLO.
    Unreachable,
    /// The identity-only (480) fallback is ready (D-51-04).
    FallbackIdentity,
    /// The Steam wait ran out with Steam not running.
    SteamNotRunning,
    /// The Steam wait ran out with Steam not signed in.
    SteamNotSignedIn,
    /// Another session of the account is playing; nothing was registered with Steam.
    OtherSessionPlaying,
}

impl ReadyStatus {
    /// The TS status word.
    pub fn as_str(self) -> &'static str {
        match self {
            ReadyStatus::Ready => "ready",
            ReadyStatus::NotInited => "not-inited",
            ReadyStatus::SteamClientUpdated => "steam-client-updated",
            ReadyStatus::Unreachable => "unreachable",
            ReadyStatus::FallbackIdentity => "fallback-identity",
            ReadyStatus::SteamNotRunning => "steam-not-running",
            ReadyStatus::SteamNotSignedIn => "steam-not-signed-in",
            ReadyStatus::OtherSessionPlaying => "other-session-playing",
        }
    }
}

/// The answer of one call. It derives no formatting trait: it may hold the launch secret.
#[derive(Clone, PartialEq, Eq)]
pub struct EnsureAnswer {
    /// The outcome.
    pub status: ReadyStatus,
    /// The game may launch.
    pub ready: bool,
    /// The helper's OS-assigned port, whenever it is known: every outcome except the up-front invalid-appId
    /// rejection and a helper that never reported a LISTEN line.
    pub port: Option<u16>,
    /// The launch secret of the exact entry that was probed (same entry as `port`). Present on `ready` and
    /// `fallback-identity`.
    pub secret: Option<String>,
    /// A fixed human sentence, on every outcome that is not ready.
    pub error: Option<String>,
    /// The Steam Cloud verdict of the entry that was probed, on `ready` and `fallback-identity`
    /// ([`CloudVerdict::NOT_ASKED`] otherwise). Not on the wire: the head reads it in process.
    pub cloud: CloudVerdict,
}

impl EnsureAnswer {
    fn failed(status: ReadyStatus, port: Option<u16>, error: &str) -> EnsureAnswer {
        EnsureAnswer {
            status,
            ready: false,
            port,
            secret: None,
            error: Some(error.to_string()),
            cloud: CloudVerdict::NOT_ASKED,
        }
    }

    fn ready(status: ReadyStatus, port: u16, entry: &Entry) -> EnsureAnswer {
        EnsureAnswer {
            status,
            ready: true,
            port: Some(port),
            secret: Some(entry.secret().to_string()),
            error: None,
            cloud: entry.cloud,
        }
    }

    /// The wire result object: `{ status, ready, port?, error? }`, absent keys omitted. It never holds the
    /// secret (T-96-34): the launch secret is read from [`EnsureAnswer::secret`] in process and goes into the
    /// bridge cfg there, so no serializer here can put it on a channel.
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert("status".to_string(), json!(self.status.as_str()));
        out.insert("ready".to_string(), json!(self.ready));
        if let Some(port) = self.port {
            out.insert("port".to_string(), json!(port));
        }
        if let Some(error) = &self.error {
            out.insert("error".to_string(), json!(error));
        }
        Value::Object(out)
    }
}

/// Why a call ended without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyError {
    /// Shutdown began during a wait. Nothing more was spawned.
    ShuttingDown,
    /// The appId's helper was stopped (the user's Stop, or every helper at the sidecar's end) after this call began
    /// (WR-03). Nothing more was spawned or registered, and nothing is launched.
    Stopped,
    /// A helper could not be spawned (the TS call rejected). The caller owns the message.
    Spawn(SpawnError),
}

/// The callbacks one call is given.
pub struct EnsureOptions<'a> {
    /// Fired once, when the call first holds for Steam to start or sign in.
    pub on_waiting_for_steam: &'a mut dyn FnMut(InitFlatCause),
    /// Asked when the helper reports Steam holds the account but is not logged on. `true` launches (offline
    /// mode by choice, or no network); `false` holds as signed out.
    pub offline_by_choice: &'a mut dyn FnMut() -> bool,
    /// Asked before every real-AppID spawn. `true`: another session of the account is playing. `None`: no
    /// check.
    pub guard: Option<&'a mut dyn FnMut() -> bool>,
    /// Asked for the Steam Cloud download before every real-AppID spawn that does not reuse a live entry, once the
    /// guard passed. `None`: no download, so the helper runs with cloud off.
    pub cloud: Option<&'a mut dyn FnMut() -> CloudVerdict>,
    /// A game process of the appId's last launch is alive now. Only then is a live cloud-ready entry reused.
    pub game_running: bool,
}

/// What one readiness probe of one helper concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Ready,
    NotInited,
    AccessorMissing,
    Unreachable,
    SteamWait(InitFlatCause),
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Outcome::Ready => "ready",
            Outcome::NotInited => "not-inited",
            Outcome::AccessorMissing => "accessor-missing",
            Outcome::Unreachable => "unreachable",
            Outcome::SteamWait(_) => "steam-wait",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Probed {
    outcome: Outcome,
    port: Option<u16>,
    /// Ready only because Steam is offline by the user's choice: the helper must not serve Steam Cloud.
    offline: bool,
}

fn probed(outcome: Outcome, port: Option<u16>) -> Result<Probed, ReadyError> {
    Ok(Probed {
        outcome,
        port,
        offline: false,
    })
}

fn cause_word(cause: InitFlatCause) -> &'static str {
    match cause {
        InitFlatCause::SteamNotRunning => "steam-not-running",
        InitFlatCause::SteamNotSignedIn => "steam-not-signed-in",
        InitFlatCause::Other => "other",
    }
}

fn sleep(ctx: &HelperCtx, ms: u64) -> Result<(), ReadyError> {
    match ctx.clock.sleep(ms) {
        Slept::Done => Ok(()),
        Slept::ShuttingDown => Err(ReadyError::ShuttingDown),
    }
}

/// Looks at `check` now and then once per slice until it answers or `budget_ms` of clock time has passed.
/// `Ok(None)` is the timeout.
fn wait_until<T>(
    ctx: &HelperCtx,
    budget_ms: u64,
    mut check: impl FnMut() -> Option<T>,
) -> Result<Option<T>, ReadyError> {
    let start = ctx.clock.now_ms();
    loop {
        if let Some(found) = check() {
            return Ok(Some(found));
        }
        let elapsed = ctx.clock.now_ms().saturating_sub(start);
        if elapsed >= budget_ms {
            return Ok(None);
        }
        sleep(ctx, LINE_POLL_SLICE_MS.min(budget_ms - elapsed))?;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Init {
    Seen,
    Exited,
    Timeout,
}

/// Waits up to the port budget for the entry's own LISTEN port. `None`: no port (the child exited first, or
/// the budget passed).
fn wait_for_port(ctx: &HelperCtx, entry: &Entry) -> Result<Option<u16>, ReadyError> {
    let found = wait_until(ctx, PORT_WAIT_BUDGET_MS, || {
        let state = entry.snapshot();
        match state.port {
            Some(port) => Some(Some(port)),
            None if state.exited => Some(None),
            None => None,
        }
    })?;
    Ok(found.flatten())
}

/// Waits up to the READY budget for the entry's READY line. A reused entry that already reported READY
/// answers at once; a child that exits first answers `Exited`.
fn wait_for_init(ctx: &HelperCtx, entry: &Entry) -> Result<Init, ReadyError> {
    let found = wait_until(ctx, INIT_WAIT_BUDGET_MS, || {
        let state = entry.snapshot();
        if state.init_outcome.is_some() {
            Some(Init::Seen)
        } else if state.exited {
            Some(Init::Exited)
        } else {
            None
        }
    })?;
    Ok(found.unwrap_or(Init::Timeout))
}

/// Waits (bounded) for the entry's own LISTEN port, then polls its HEALTH/HELLO/WHOAMI against it: the shared
/// shape for a full-AppID helper and the 480 fallback. It fires no `steamBridgeSetupRequired`; the caller owns
/// every observable side effect, because the same outcome means something different at each stage. Its only log
/// is the READY-wait timeout and the two lines the TS wrote inside the poll.
fn probe_readiness(
    ctx: &HelperCtx,
    entry: &Entry,
    mut offline_by_choice: Option<&mut dyn FnMut() -> bool>,
) -> Result<Probed, ReadyError> {
    let Some(port) = wait_for_port(ctx, entry)? else {
        return probed(Outcome::Unreachable, None);
    };

    match wait_for_init(ctx, entry)? {
        Init::Exited => return probed(Outcome::Unreachable, Some(port)),
        Init::Timeout => log::warn!(
            "bridge helper [{}] never reported READY within {INIT_WAIT_BUDGET_MS}ms -- probing anyway",
            entry.app_id
        ),
        Init::Seen => {}
    }

    // 261027-aue: a full-AppID helper whose InitFlat failed with a known Steam-state text has a result that is
    // already known, so the polls are skipped.
    if !entry.identity_only {
        let state = entry.snapshot();
        if state.init_outcome == Some(InitOutcome::Failed) {
            let cause = classify_init_flat_error(state.init_error.as_deref());
            if cause != InitFlatCause::Other {
                return probed(Outcome::SteamWait(cause), Some(port));
            }
        }
    }

    for _ in 0..POLL_ATTEMPTS {
        sleep(ctx, POLL_INTERVAL_MS)?;
        let ProbeResult {
            health_ok,
            auth_ok,
            whoami_ok,
            accessor_missing,
            not_signed_in,
            not_logged_on,
            whoami_timed_out,
        } = ctx.probe.probe(port, entry.secret());

        if !health_ok || whoami_timed_out {
            continue;
        }

        if !auth_ok {
            // An auth bug must not masquerade as not-inited: that would trigger the 480 fallback (WR-03,
            // T-96-16). The secret is never logged.
            log::warn!(
                "bridge helper [{}] rejected the readiness probe's HELLO (launch-secret authentication failed) (WR-03)",
                entry.app_id
            );
            return probed(Outcome::Unreachable, Some(port));
        }

        if whoami_ok {
            return probed(Outcome::Ready, Some(port));
        }

        if accessor_missing {
            return probed(Outcome::AccessorMissing, Some(port));
        }

        // InitFlat succeeded but Steam is parked at its sign-in screen: only WHOAMI's account check can tell.
        // The same bounded hold as the InitFlat `ConnectToGlobalUser failed` text, a fresh helper per interval.
        // Full-AppID helpers only: the identity-only (480) fallback keeps reporting not-inited.
        if not_signed_in && !entry.identity_only {
            return probed(
                Outcome::SteamWait(InitFlatCause::SteamNotSignedIn),
                Some(port),
            );
        }

        // Round 3: Steam holds the account but is not logged on. Offline mode by choice launches. Anything else
        // is a sign-out that kept the account ("Logged In Elsewhere"), so it takes the same hold. A caller with
        // no offline check keeps the old launch behaviour.
        if not_logged_on && !entry.identity_only {
            let by_choice = match offline_by_choice.as_mut() {
                Some(ask) => ask(),
                None => true,
            };
            log::info!(
                "bridge helper [{}] Steam holds the account but is not logged on -- {}",
                entry.app_id,
                if by_choice {
                    "offline by choice, launching"
                } else {
                    "not offline by choice (signed out), holding"
                }
            );
            return if by_choice {
                Ok(Probed {
                    outcome: Outcome::Ready,
                    port: Some(port),
                    offline: true,
                })
            } else {
                probed(
                    Outcome::SteamWait(InitFlatCause::SteamNotSignedIn),
                    Some(port),
                )
            };
        }

        return probed(Outcome::NotInited, Some(port));
    }

    probed(Outcome::Unreachable, Some(port))
}

/// Asks Mac Steam to open. A failed open is not fatal: the loop still waits, the user may start Steam by hand.
/// macOS only (the bridge is macOS). The failure is logged as a word, never the opener's text.
fn start_steam(ctx: &HelperCtx) {
    if ctx.platform != "darwin" {
        return;
    }
    if ctx.opener.open(STEAM_OPEN_URL).is_err() {
        log::warn!("startSteamDefault: could not open Steam");
    }
}

/// The per-call spawn state: the pin is resolved at most once per call, and only when a spawn will happen.
struct Spawns<'a> {
    ctx: &'a HelperCtx,
    app_id: &'a str,
    pinned: Option<Option<PathBuf>>,
    /// The stop generation this call started under (WR-03): a stop of the appId, or of every helper, after it
    /// makes every later spawn of this call answer [`ReadyError::Stopped`].
    stamp: StopStamp,
}

impl Spawns<'_> {
    /// The helper for the appId: a live entry as it is (no pin resolved, nothing spawned), otherwise a new
    /// spawn with the pin of this call. A call a stop has overtaken spawns nothing (WR-03): the stamp is checked
    /// before the pin is resolved, and again under the registry lock right before the entry is inserted.
    fn spawn(
        &mut self,
        identity_only: bool,
        cloud: CloudVerdict,
    ) -> Result<Arc<Entry>, ReadyError> {
        if !self.ctx.registry.is_current(self.app_id, self.stamp) {
            return Err(ReadyError::Stopped);
        }
        let live = self.ctx.registry.get(self.app_id).is_some();
        let pin = if live {
            None
        } else {
            self.pinned
                .get_or_insert_with(|| self.ctx.pin.resolve())
                .clone()
        };
        // 96 IN-07: the pin wait answers `None` when shutdown begins, which must not read as an unpinned spawn.
        if self.ctx.shutdown.token().is_cancelled() {
            return Err(ReadyError::ShuttingDown);
        }
        ensure_spawned_for(
            self.ctx,
            self.app_id,
            identity_only,
            pin.as_deref(),
            Some(self.stamp),
            cloud,
        )
        .map_err(|error| match error {
            SpawnError::Stopped => ReadyError::Stopped,
            other => ReadyError::Spawn(other),
        })
    }
}

/// The other-session check for the next spawn: asked only when a guard was given and no live entry exists
/// (a live entry is reused, its InitFlat already ran).
fn other_session_playing(
    ctx: &HelperCtx,
    app_id: &str,
    guard: &mut Option<&mut dyn FnMut() -> bool>,
) -> bool {
    match guard.as_mut() {
        Some(ask) if ctx.registry.get(app_id).is_none() => ask(),
        _ => false,
    }
}

/// The Steam Cloud download of one call.
struct Cloud<'a> {
    ask: Option<&'a mut dyn FnMut() -> CloudVerdict>,
    /// A slow download that did not end ready: its verdict stands for the rest of the call.
    gave_up: Option<CloudVerdict>,
    /// Clock time spent downloading, which the Steam wait's budget does not count.
    spent_ms: u64,
}

/// What goes before a full-AppID spawn: the other-session check, then the Steam Cloud download (261230-vn4, D-05),
/// and the answer is the verdict the spawn is made under. `None`: another session is playing, so nothing is
/// spawned. A live entry is reused as it is, and a call a stop has overtaken spawns nothing, so neither downloads.
fn before_full_spawn(
    ctx: &HelperCtx,
    app_id: &str,
    stamp: StopStamp,
    guard: &mut Option<&mut dyn FnMut() -> bool>,
    cloud: &mut Cloud<'_>,
) -> Option<CloudVerdict> {
    if other_session_playing(ctx, app_id, guard) {
        return None;
    }
    if ctx.registry.get(app_id).is_some() || !ctx.registry.is_current(app_id, stamp) {
        return Some(CloudVerdict::NOT_ASKED);
    }
    if let Some(verdict) = cloud.gave_up {
        return Some(verdict);
    }
    let Some(ask) = cloud.ask.as_mut() else {
        return Some(CloudVerdict::NOT_ASKED);
    };
    let before = ctx.clock.now_ms();
    let verdict = ask();
    let took = ctx.clock.now_ms().saturating_sub(before);
    cloud.spent_ms = cloud.spent_ms.saturating_add(took);
    if took >= SLOW_SYNC_MS && !verdict.is_ready() {
        cloud.gave_up = Some(verdict);
    }
    // Another device may have started playing while the download ran, and the spawn registers "playing" at once.
    if took >= STALE_GUARD_MS
        && ctx.registry.is_current(app_id, stamp)
        && other_session_playing(ctx, app_id, guard)
    {
        return None;
    }
    Some(verdict)
}

/// Stops the registered helper of `app_id` as [`Registry::retire`](super::registry::Registry::retire) does, and waits
/// for its process to be gone. `false`: it had not ended within [`EXIT_WAIT_MS`].
fn retire_and_wait(ctx: &HelperCtx, app_id: &str) -> Result<bool, ReadyError> {
    let Some(entry) = ctx.registry.get(app_id) else {
        return Ok(true);
    };
    ctx.registry.retire(app_id);
    let gone = wait_until(ctx, EXIT_WAIT_MS, || entry.snapshot().exited.then_some(()))?;
    Ok(gone.is_some())
}

/// Stops the cloud-ready helper an earlier call left behind. A helper that does not end leaves Steam with the app
/// still open, so no download could be trusted: the call then runs with cloud off.
fn retire_stale(ctx: &HelperCtx, app_id: &str, cloud: &mut Cloud<'_>) -> Result<(), ReadyError> {
    let Some(entry) = ctx.registry.get(app_id).filter(|e| e.cloud.is_ready()) else {
        return Ok(());
    };
    log::info!(
        "ensureBridgeHelperReady: the cloud-ready helper of appId {app_id} has no running game -- stopping it, so this launch downloads again"
    );
    if !retire_and_wait(ctx, app_id)? {
        log::warn!(
            "ensureBridgeHelperReady: the stopped helper of appId {app_id} had not exited after {EXIT_WAIT_MS}ms -- this session runs with cloud off"
        );
        cloud.gave_up = Some(CloudVerdict::Off {
            reason: CloudOff::NoAnswer,
            has_cloud: entry.cloud.has_cloud(),
        });
    }
    Ok(())
}

fn other_session_answer() -> EnsureAnswer {
    EnsureAnswer::failed(
        ReadyStatus::OtherSessionPlaying,
        None,
        "Another session of this Steam account is playing; starting a bridged game now would sign one session out",
    )
}

fn setup_required(ctx: &HelperCtx, frame: Value) {
    ctx.frontend
        .emit("steamBridgeSetupRequired", Value::Array(vec![frame]));
}

/// D-51-01/D-06/D-51-04: lazily spawns a per-appId bridge helper, waits (bounded) for its own LISTEN port and
/// READY line, then polls its HEALTH/HELLO/WHOAMI, and answers an observable result rather than assuming
/// success.
///
/// * HEALTH, HELLO and WHOAMI ok: `ready` (`fallback-identity` when the probed entry is the identity-only one).
/// * A full helper whose WHOAMI is not ok: the full child is stopped and an identity-only (480) helper started
///   for the same appId. If that one is ready: `fallback-identity`, no setup frame. If it fails too: `not-inited`
///   with exactly one setup frame.
/// * No port, no HEALTH within the poll budget, or a refused HELLO: `unreachable` with a setup frame, and no
///   fallback (an unreachable process proves nothing about whether Steam would accept the real AppID).
/// * A live entry is reused as it is, except one whose InitFlat failed (it can never become ready: it is stopped
///   and respawned), a reused 480 helper that is no longer ready (a fresh full-AppID helper replaces it) and one
///   spawned with `--cloud ready` whose game is not running ([`EnsureOptions::game_running`]).
/// * A known Steam-state failure enters the bounded wait: Steam is started when it is not running, the caller is
///   told once, and a fresh helper is respawned every interval until it is ready or the budget passes, which
///   answers `steam-not-running` or `steam-not-signed-in` with one setup frame (`fallbackAvailable: false`). The
///   480 fallback is never tried for these causes.
/// * A helper spawned with `--cloud ready` that is ready only because Steam is offline by choice is replaced by one
///   spawned without it.
/// * `guard` answering playing before a real-AppID spawn ends the call as `other-session-playing` with nothing
///   spawned and no setup frame: the caller owns the message.
/// * `cloud` is asked after the guard passed, before each real-AppID spawn that makes a new entry. Its verdict
///   decides `--cloud ready` and rides the answer. A download of 5 s or more has the guard asked again, one of 10 s
///   or more that did not end ready is not repeated, and its time is not part of the Steam wait's budget.
pub fn ensure_ready(
    ctx: &HelperCtx,
    app_id: &str,
    opts: EnsureOptions<'_>,
) -> Result<EnsureAnswer, ReadyError> {
    let EnsureOptions {
        on_waiting_for_steam,
        offline_by_choice,
        mut guard,
        cloud,
        game_running,
    } = opts;
    let mut cloud = Cloud {
        ask: cloud,
        gave_up: None,
        spent_ms: 0,
    };

    if !is_valid_app_id(app_id) {
        // T-28-04: the TS echoed the id in both places; neither does here.
        log::warn!("ensureBridgeHelperReady: rejected a non-numeric appId (T-24-07)");
        return Ok(EnsureAnswer::failed(
            ReadyStatus::Unreachable,
            None,
            "Invalid appId",
        ));
    }

    // InitFlat runs once per helper process: a failed one can never recover.
    if ctx
        .registry
        .get(app_id)
        .is_some_and(|e| e.snapshot().init_outcome == Some(InitOutcome::Failed))
    {
        ctx.registry.retire(app_id);
    }

    // WR-03: taken before the first spawn and never refreshed, so a stop at any later point (the 60 s Steam hold
    // included) overtakes this call. The machine's own replacements go through `retire`, which keeps it current.
    let mut spawns = Spawns {
        ctx,
        app_id,
        pinned: None,
        stamp: ctx.registry.stamp(app_id),
    };

    // Whatever left it behind, a helper with cloud on serves the files as they were when it was spawned.
    if !game_running {
        retire_stale(ctx, app_id, &mut cloud)?;
    }

    // A full-AppID spawn registers "playing" with Steam the moment its InitFlat runs, so it is the one place
    // the other-session check has to come first.
    let reusing_identity_only = ctx.registry.get(app_id).is_some_and(|e| e.identity_only);
    let Some(verdict) = before_full_spawn(ctx, app_id, spawns.stamp, &mut guard, &mut cloud) else {
        return Ok(other_session_answer());
    };
    let mut entry = spawns.spawn(false, verdict)?;
    let mut probe = probe_readiness(ctx, &entry, Some(&mut *offline_by_choice))?;

    // A 480 helper left registered by an earlier call answers for that call's Steam session only. If it no
    // longer does, its failure says nothing about this launch: start over from a fresh full-AppID helper.
    if reusing_identity_only && probe.outcome != Outcome::Ready {
        log::info!(
            "ensureBridgeHelperReady: the reused identity-only (480) helper for appId {app_id} is no longer ready ({}) -- respawning a full-AppID helper",
            probe.outcome.as_str()
        );
        ctx.registry.retire(app_id);
        let Some(verdict) = before_full_spawn(ctx, app_id, spawns.stamp, &mut guard, &mut cloud)
        else {
            return Ok(other_session_answer());
        };
        entry = spawns.spawn(false, verdict)?;
        probe = probe_readiness(ctx, &entry, Some(&mut *offline_by_choice))?;
    }

    // The wait's start on the clock, and the download time already spent by then.
    let mut wait_start: Option<(u64, u64)> = None;
    let mut steam_started = false;
    let mut notified = false;
    let SteamWaitSchedule {
        budget_ms,
        interval_ms,
    } = ctx.steam_wait;
    loop {
        while let Outcome::SteamWait(cause) = probe.outcome {
            let (started, spent_before) =
                *wait_start.get_or_insert_with(|| (ctx.clock.now_ms(), cloud.spent_ms));
            // The helper that reported the hold is stopped before anyone is told: it has nothing more to say, and
            // the recorded TS logged the stop ahead of the wait notice (its notice push awaits the title and the
            // seq, so the stop ran first). The golden replay holds the two lines in that order (96-12).
            ctx.registry.retire(app_id);
            if !notified {
                notified = true;
                on_waiting_for_steam(cause);
            }
            if cause == InitFlatCause::SteamNotRunning && !steam_started {
                steam_started = true;
                start_steam(ctx);
            }
            sleep(ctx, interval_ms)?;
            // The budget is checked BEFORE every new spawn (T-aue-02, T-96-17).
            // A download is not time spent waiting for Steam: it never makes the hold give up sooner.
            let elapsed = ctx
                .clock
                .now_ms()
                .saturating_sub(started)
                .saturating_sub(cloud.spent_ms - spent_before);
            if elapsed >= budget_ms {
                log::warn!(
                    "ensureBridgeHelperReady: gave up waiting for Steam for appId {app_id} ({}) after {elapsed}ms",
                    cause_word(cause)
                );
                setup_required(
                    ctx,
                    json!({
                        "appName": app_id,
                        "reason": cause_word(cause),
                        "fallbackAvailable": false,
                    }),
                );
                let (status, error) = if cause == InitFlatCause::SteamNotRunning {
                    (
                        ReadyStatus::SteamNotRunning,
                        "Steam did not start within the wait budget",
                    )
                } else {
                    (
                        ReadyStatus::SteamNotSignedIn,
                        "Steam did not finish signing in within the wait budget",
                    )
                };
                return Ok(EnsureAnswer::failed(status, None, error));
            }
            // The hold respawns a full-AppID helper each interval: a Steam that signed in during the wait may be
            // signed in beside a PC that is playing, so ask again before this one registers.
            let Some(verdict) =
                before_full_spawn(ctx, app_id, spawns.stamp, &mut guard, &mut cloud)
            else {
                return Ok(other_session_answer());
            };
            entry = spawns.spawn(false, verdict)?;
            probe = probe_readiness(ctx, &entry, Some(&mut *offline_by_choice))?;
        }

        // Steam can be offline by choice after a download said ready (261230-vn4). Nothing can be synced then, so the
        // helper is replaced by one with cloud off, and nothing is downloaded again in this call.
        if !(probe.offline && entry.cloud.is_ready()) {
            break;
        }
        log::info!(
            "ensureBridgeHelperReady: Steam is offline for appId {app_id} -- replacing the cloud-ready helper with one with cloud off"
        );
        cloud.gave_up = Some(CloudVerdict::Off {
            reason: CloudOff::Offline,
            has_cloud: entry.cloud.has_cloud(),
        });
        retire_and_wait(ctx, app_id)?;
        let Some(verdict) = before_full_spawn(ctx, app_id, spawns.stamp, &mut guard, &mut cloud)
        else {
            return Ok(other_session_answer());
        };
        entry = spawns.spawn(false, verdict)?;
        probe = probe_readiness(ctx, &entry, Some(&mut *offline_by_choice))?;
    }

    match probe.outcome {
        Outcome::Unreachable => {
            if probe.port.is_none() {
                log::warn!(
                    "ensureBridgeHelperReady: bridge helper for appId {app_id} never reported a LISTEN port within the poll budget"
                );
            } else {
                log::warn!(
                    "ensureBridgeHelperReady: bridge helper unreachable within the poll budget for appId {app_id} (D-06 observable failure)"
                );
            }
            // It serves no launch, so with cloud on it must not be there for a later one to reuse.
            if entry.cloud.is_ready() {
                ctx.registry.retire(app_id);
            }
            setup_required(ctx, json!({ "appName": app_id, "reason": "unreachable" }));
            Ok(EnsureAnswer::failed(
                ReadyStatus::Unreachable,
                probe.port,
                "Bridge helper unreachable within the poll budget",
            ))
        }
        Outcome::Ready => {
            let port = probe.port.unwrap_or_default();
            let status = if entry.identity_only {
                ReadyStatus::FallbackIdentity
            } else {
                ReadyStatus::Ready
            };
            Ok(EnsureAnswer::ready(status, port, &entry))
        }
        Outcome::AccessorMissing => {
            // quick 261113-n39: InitFlat succeeded but the helper could not resolve SteamUser. The 480
            // fallback loads the same dylib, so it cannot help, and bottled Steam is not offered for a bridge
            // defect.
            let error = format!(
                "Steam client updated; bridge helper could not resolve SteamUser for appId {app_id} -- bridge needs an update"
            );
            log::warn!("ensureBridgeHelperReady: {error} (quick 261113-n39)");
            ctx.registry.retire(app_id);
            setup_required(
                ctx,
                json!({
                    "appName": app_id,
                    "reason": "steam-client-updated",
                    "fallbackAvailable": false,
                }),
            );
            Ok(EnsureAnswer::failed(
                ReadyStatus::SteamClientUpdated,
                probe.port,
                &error,
            ))
        }
        Outcome::NotInited => not_inited(ctx, app_id, &entry, probe, &mut spawns),
        // The wait loop above only ends on a non-wait outcome; were it ever reached, the call has no answer to
        // give for a hold, so it reports the helper unreachable rather than panicking.
        Outcome::SteamWait(_) => Ok(EnsureAnswer::failed(
            ReadyStatus::Unreachable,
            probe.port,
            "Bridge helper unreachable within the poll budget",
        )),
    }
}

/// The one helper-readiness seam of a bridged Play (`ensureLaunchHelperReady` twin): the wait notice, the
/// offline-by-choice read, the other-session guard and [`ensure_ready`], in the order the launch has always made
/// them.
///
/// * The wait notice begins once, on the first Steam-state hold, and ends when this call returns by any path
///   (a notice never changes the launch's result).
/// * `offline` is the Play's own connectivity reading: a launch with no network goes ahead whatever Steam's own
///   offline setting says. Otherwise the choice is read lazily, only when WHOAMI says not-logged-on, and an
///   unreadable file (`None`) launches: offline by choice is `offline || choice != Some(false)`.
/// * `guard` is asked before every real-AppID spawn that does not reuse a live entry, never before the 480
///   fallback (see [`ensure_ready`]).
/// * `game_running`: a game process of the appId's last launch is alive ([`EnsureOptions::game_running`]).
/// * `download_cloud` turns the Steam Cloud download on ([`sync_before_launch`], which never asks for an offline
///   launch or off macOS). `false` runs no download, so the helper gets no cloud.
pub fn ensure_for_launch(
    ctx: &HelperCtx,
    app_id: &str,
    offline: bool,
    guard: Option<&mut dyn FnMut() -> bool>,
    download_cloud: bool,
    game_running: bool,
) -> Result<EnsureAnswer, ReadyError> {
    let mut notice = WaitNotice::new(app_id);
    let result = {
        let mut on_waiting = |cause: InitFlatCause| notice.begin(ctx, cause);
        let mut offline_by_choice = || offline || ctx.offline.wants_offline_mode() != Some(false);
        let mut download = || sync_before_launch(ctx, app_id, offline);
        ensure_ready(
            ctx,
            app_id,
            EnsureOptions {
                on_waiting_for_steam: &mut on_waiting,
                offline_by_choice: &mut offline_by_choice,
                guard: guard.map(|g| -> &mut dyn FnMut() -> bool { g }),
                cloud: download_cloud.then_some(&mut download as &mut dyn FnMut() -> CloudVerdict),
                game_running,
            },
        )
    };
    notice.end(ctx);
    result
}

const NOT_INITED_ERROR: &str =
    "Bridge helper process is up but not initialized against a live Steam session";

fn not_inited_frame(ctx: &HelperCtx, app_id: &str) {
    setup_required(ctx, json!({ "appName": app_id, "reason": "not-inited" }));
}

/// The full helper's own WHOAMI failed (or the 480 helper's did): attempt the identity-only fallback before
/// reporting anything, once per call.
fn not_inited(
    ctx: &HelperCtx,
    app_id: &str,
    entry: &Entry,
    probe: Probed,
    spawns: &mut Spawns<'_>,
) -> Result<EnsureAnswer, ReadyError> {
    if entry.identity_only {
        // D-51-04: the identity-only (480) fallback also failed WHOAMI, so Steam itself is not signed in or
        // running and there is nothing left to fall back to. Exactly one setup frame for the whole call.
        log::warn!(
            "ensureBridgeHelperReady: identity-only fallback also failed to initialize against a live Steam session for appId {app_id} (D-51-04)"
        );
        not_inited_frame(ctx, app_id);
        return Ok(EnsureAnswer::failed(
            ReadyStatus::NotInited,
            probe.port,
            NOT_INITED_ERROR,
        ));
    }

    log::info!(
        "ensureBridgeHelperReady: full-AppID WHOAMI failed for appId {app_id} -- attempting an identity-only (480) fallback (D-51-04)"
    );
    ctx.registry.retire(app_id);
    // The full helper's verdict goes along, never as ready: the user is told what this session does not have.
    let fallback = spawns.spawn(true, entry.cloud)?;
    let fallback_probe = probe_readiness(ctx, &fallback, None)?;

    if fallback_probe.outcome == Outcome::Ready {
        log::info!(
            "ensureBridgeHelperReady: identity-only fallback is ready for appId {app_id} (D-51-04) -- AppID-scoped interfaces answer as stubs"
        );
        return Ok(EnsureAnswer::ready(
            ReadyStatus::FallbackIdentity,
            fallback_probe.port.unwrap_or_default(),
            &fallback,
        ));
    }

    // Steam did not accept the identity-only fallback either: one setup frame, reason not-inited. The failed
    // 480 helper is deliberately left registered; the next call stops and respawns it because its InitFlat
    // failed.
    log::warn!(
        "ensureBridgeHelperReady: identity-only fallback also failed to initialize for appId {app_id} -- Steam refused a session for both the real AppID and the identity-only 480 fallback (D-51-04)"
    );
    not_inited_frame(ctx, app_id);
    Ok(EnsureAnswer::failed(
        ReadyStatus::NotInited,
        fallback_probe.port,
        NOT_INITED_ERROR,
    ))
}

#[cfg(test)]
mod tests;
