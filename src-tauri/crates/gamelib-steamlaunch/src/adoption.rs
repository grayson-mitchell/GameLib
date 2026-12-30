//! Mac Steam adoption and restart-on-Play (90.2-13, SC2, D-14): the port of `macSteamAdoption.ts`,
//! `adoptionStatus.ts`, `adoptionWatch.ts`, `playAdoption.ts`, the install route's adoption tail
//! (`installRouteShell.ts` `adoptionTail`), the unadopted native uninstall
//! (`uninstallRouteShell.ts` `uninstallUnadoptedNativeDirectly`) and the `steamAdoptionState` frame
//! listener (`mirror/oneWayFrames.ts` `registerSteamAdoptionStateListener`).
//!
//! | TypeScript | Rust |
//! | --- | --- |
//! | `readPendingAdoption`, `parsePendingAdoption` | [`read_pending`], [`PendingRecord::parse`] |
//! | `readAcfSnapshot`, `isSteamAdoptedAcf` | [`read_acf_snapshot`], [`is_steam_adopted_acf`] |
//! | `decidePlayAdoption` | [`decide_play_adoption`] |
//! | `probeSteamPid`, `listSteamClientPids` | [`probe_steam_pid`], [`list_steam_client_pids`] |
//! | `restartSteamForAdoption`, `createRestartDeps` | `restart_steam` (private), ruling 5 below |
//! | `getSteamAdoptionStatus`, `answerSteamAdoptionStatus` | [`adoption_status`] |
//! | `pushSteamAdoptionStatus`, `noteAdoptionSignedIn` | [`push_status`], [`note_signed_in`] |
//! | `restartSteamNowForAdoption`, `answerSteamAdoptionRestartNow` | [`restart_now`] |
//! | `openSteamForAdoption`, `answerSteamAdoptionOpenSteam` | [`open_steam`] |
//! | `gatePlayOnAdoption`, `pushAdoptRestartRefusal` | [`play_gate`] |
//! | `recordAndWatchPendingAdoption`, `readSteamAdoption` | [`watch_pending`], [`read_adoption`] |
//! | `clearAndUnwatchPendingAdoption` | [`clear_and_unwatch`], [`clear_and_push`] (the clear without the unwatch) |
//! | `registerSteamAdoptionStateListener` (the frame) | [`on_adoption_state`] |
//! | `resumeAdoptionWatches`, `migrateRestartHolds` | [`boot_rewatch`], [`boot_migrate`] |
//! | `adoptionTail` | [`adoption_tail`] |
//! | `uninstallUnadoptedNativeDirectly`, `uninstallNative` | [`uninstall_unadopted`], [`uninstall_native`] |
//!
//! The record. The pending-adoption record lives in `store_cache/steam_pending_adoption` and is read,
//! written and removed only through [`LaunchStore`](crate::ports::LaunchStore) (T-90.2-29). A stored
//! value that fails validation reads as no record, never as an error.
//!
//! The watch moves in process. The steampoll adoption watch (`steampoll_adoption_watch`) runs in the
//! poll crate; its event reached TypeScript as the `steamAdoptionState` sidecar-internal frame. The shell
//! now hands that event to [`on_adoption_state`], which does what the TS listener did (adopted: clear the
//! record, drop the signed-in note, push the page status, unwatch; not adopted: store the signed-in note,
//! push the page status). The signed-in notes and the push sequence are Rust's ([`AdoptionState`]), so
//! 90.2-25 can retire the frame and its listener.
//!
//! Ruling 5. The restart refusal reads the owner's bridge-session set first
//! ([`LaunchOwner::running_bridged_app_id`](crate::ports::LaunchOwner::running_bridged_app_id), the
//! lowest appId), then the Mac running-appId read (`steampoll_read_running_app_id`), and refuses while
//! either is non-zero. An owner that cannot say refuses too (fail closed): Steam is never quit while a
//! bridged session may be recorded (T-90.2-27). There is no Rust-to-TS call.
//!
//! Processes (D-19). `steam://exit` and the Play gate's `steam://rungameid` relaunch are `open -g`
//! `SpawnClass::Helper` spawns on macOS (the TS `openUrlDetached` / `openExternal(url, {activate:
//! false})`) and the Rust opener elsewhere; Restart Steam now and Open Steam relaunch through the Rust
//! opener (`steam://open/main`, in front). The quit is that polite URL, never a kill. Every probe
//! (`pgrep`, `tasklist`) is a bounded `Helper` spawn. The 30 s quit wait sleeps on
//! [`Clock::sleep`](crate::ports::Clock::sleep), which races the shutdown token; a cancelled wait relaunches
//! nothing. Each op holds a Shutdown registrant only while its own work is in flight; the steampoll watch
//! it registers runs in the poll crate, under that crate's own exit handling, so no registrant is held
//! for the watch's lifetime (a registrant held past the work makes exit wait for nothing). The boot pass
//! ([`boot_rewatch`]) is one bounded pass over the stored records and never waits on Steam.
//!
//! Idempotency (probe STM-02-p3d). Restart Steam now runs inside the shared Steam launch single flight:
//! a second press while a restart is in flight joins it ([`FlightBegin::Join`]) and answers
//! `in-progress`, so Steam is quit and relaunched once.
//!
//! Secret hygiene (T-28-04): log lines carry an appId, an outcome word or a count, never a path, a
//! baseline or an argument.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::direct::{NoticeSeq, STEAM_REQUEST_NOTICE};
use crate::ports::{EndOnDrop, FlightBegin, LaunchCtx, SpawnRequest};
use crate::procscan::windows_system32_path;
use crate::stop::{send_done, SteamLibraries, GAME_STATUS_UPDATE};

/// `RESTART_QUIT_TIMEOUT_MS`: the graceful quit is bounded; Steam is never killed.
pub const RESTART_QUIT_TIMEOUT: Duration = Duration::from_millis(30_000);
/// `RESTART_POLL_MS`: how often the quit wait probes whether Steam is gone.
pub const RESTART_POLL: Duration = Duration::from_millis(500);
/// How many Steam-process probes in a row may fail, whether the helper could not run (no exit code, not
/// timed out) or ran and failed, before the quit wait gives up with `RestartResult::ProbeFailed` (90.2-41,
/// 90.5-05 todo 27). A probe that answers resets the count.
pub const RESTART_PROBE_FAILURE_LIMIT: u32 = 3;
/// The macOS `pgrep -x steam_osx` bound (`probeMacSteamPid`, `probeSteamRunning`).
pub const MAC_PGREP_TIMEOUT: Duration = Duration::from_millis(2_000);
/// The Windows and Linux client-process probe bound (`steamClientProcess.ts` `PROBE_TIMEOUT_MS`).
pub const CLIENT_PROBE_TIMEOUT: Duration = Duration::from_millis(5_000);
/// The owed go-offline record under the app folder (`MAC_STEAM_OFFLINE_OWED_FILE`, gamelib-steamcm).
pub const MAC_STEAM_OFFLINE_OWED_FILE: &str = "mac-steam-offline-owed.json";
/// The page status frame (D-15).
pub const ADOPTION_STATUS_CHANGED: &str = "steamAdoptionStatusChanged";
/// Brings Steam up in front (Restart Steam now, Open Steam, the signed-out Play).
pub const STEAM_OPEN_MAIN: &str = "steam://open/main";
/// The graceful quit.
pub const STEAM_EXIT: &str = "steam://exit";
/// The largest appmanifest read for a snapshot (`gamelib_steamfiles` `ACF_MAX_BYTES`).
pub const ACF_SNAPSHOT_MAX_BYTES: u64 = 4 * 1024 * 1024;

const READ_RUNNING_APP_ID: &str = "steampoll_read_running_app_id";
const ADOPTION_READ: &str = "steampoll_adoption_read";
const ADOPTION_WATCH: &str = "steampoll_adoption_watch";
const ADOPTION_UNWATCH: &str = "steampoll_adoption_unwatch";
const POLL_STATUS: &str = "steampoll_status";
const HOLD_DRAIN: &str = "steampoll_hold_drain";
const HOLD_DISCARD: &str = "steampoll_hold_discard";
const ACF_READ_STATE: &str = "steampoll_acf_read_state";
/// The single-flight runner every Steam launch and restart shares.
const STEAM_RUNNER: &str = "steam";
/// `parseExecReply`'s text for a reply it cannot read.
const UNREADABLE_EXEC: &str = "The Steam install service gave no usable reply";
/// The optional boolean members `parseExecReply` keeps.
const EXEC_FLAGS: [&str; 5] = [
    "abort",
    "handedOffToSteam",
    "refused",
    "failed",
    "clearPendingAdoption",
];

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The value the Steam single flight settles a restart with (`STEAM_RESTART_FLIGHT_VALUE`), never a
/// launch's boolean, so a Play that joined is not answered as a failed launch.
pub fn restart_flight_value() -> Value {
    json!({ "steamRestart": true })
}

/// A Steam appId argument from the renderer: one to ten digits (`isSteamAppIdArg`).
pub fn is_steam_app_id_arg(value: &str) -> bool {
    (1..=10).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit())
}

/// `NUMERIC_APP_ID` (`/^\d+$/`), the rule a `steam://` URL is built under.
fn is_numeric_app_id(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

// ---------------------------------------------------------------------------------------------
// The per-boot state and narrow ports
// ---------------------------------------------------------------------------------------------

/// The last watch reading kept for one app: whether Steam is signed in (D-03) and whether it runs
/// (G-90.4-2). Each is `None` when the reading could not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reading {
    signed_in: Option<bool>,
    steam_running: Option<bool>,
}

/// What the TS kept in `steamInstallRuntime.adoption`: the last (signedIn, steamRunning) reading per
/// appId (D-03) and the page-status push sequence (D-07, strictly increasing). One per boot.
#[derive(Default)]
pub struct AdoptionState {
    readings: Mutex<HashMap<String, Reading>>,
    push_seq: Mutex<u64>,
}

impl AdoptionState {
    pub fn new() -> AdoptionState {
        AdoptionState::default()
    }

    /// The signed-in note for `app_id`: `None` when none was ever noted, `Some(None)` for a noted
    /// unknown.
    pub fn signed_in(&self, app_id: &str) -> Option<Option<bool>> {
        locked(&self.readings).get(app_id).map(|r| r.signed_in)
    }

    /// Whether Steam ran at the last reading for `app_id`: `None` when nothing is noted or the reading
    /// could not say.
    pub fn steam_running(&self, app_id: &str) -> Option<bool> {
        locked(&self.readings)
            .get(app_id)
            .and_then(|r| r.steam_running)
    }

    /// Stores a signed-in note and leaves whether Steam runs as it was.
    pub fn set_signed_in(&self, app_id: &str, signed_in: Option<bool>) {
        locked(&self.readings)
            .entry(app_id.to_string())
            .or_default()
            .signed_in = signed_in;
    }

    /// Stores both readings.
    pub fn set_reading(&self, app_id: &str, signed_in: Option<bool>, steam_running: Option<bool>) {
        locked(&self.readings).insert(
            app_id.to_string(),
            Reading {
                signed_in,
                steam_running,
            },
        );
    }

    /// Drops both readings.
    pub fn forget_reading(&self, app_id: &str) {
        locked(&self.readings).remove(app_id);
    }

    fn next_push_seq(&self) -> u64 {
        let mut seq = locked(&self.push_seq);
        *seq += 1;
        *seq
    }
}

/// The parsed members of one appmanifest (`steamfiles_read_acf`). `ports.rs` is frozen, so this is a
/// narrow trait here. Production parses in process ([`SteamfilesAcfParse`]) and never fails; a replay
/// answers `Err` where the TS read rejected (WR-01: the parsed fields are then unknown, not "not adopted").
pub trait AcfParse: Send + Sync + 'static {
    /// `(StateFlags, buildid)` of `content`: `(None, "")` when it does not parse. `Err` when the read
    /// itself failed.
    fn parse(&self, content: &[u8]) -> Result<(Option<u32>, String), String>;
}

/// [`AcfParse`] over `gamelib_steamfiles::acf::read_acf_bytes`, in process.
pub struct SteamfilesAcfParse;

impl AcfParse for SteamfilesAcfParse {
    fn parse(&self, content: &[u8]) -> Result<(Option<u32>, String), String> {
        let read = gamelib_steamfiles::acf::read_acf_bytes(content);
        Ok(match read.record {
            Some(record) if read.parsed => (record.state_flags, record.buildid.unwrap_or_default()),
            _ => (None, String::new()),
        })
    }
}

/// Everything adoption reads beyond the [`LaunchCtx`]. The shell builds one per boot (90.2-20) and shares
/// `notice_seq` with the direct launch's `DirectHost` and `libraries` with stop's `StopHost`.
#[derive(Clone)]
pub struct AdoptionHost {
    pub state: Arc<AdoptionState>,
    pub notice_seq: Arc<NoticeSeq>,
    /// The Steam libraries (`getSteamLibraries(deps, { strict: true })`) the restart-hold migration reads.
    pub libraries: Arc<dyn SteamLibraries>,
    pub acf: Arc<dyn AcfParse>,
    /// Windows: `%SystemRoot%` as the shell read it (`tasklist.exe`), `None` for the default.
    pub system_root: Option<String>,
}

// ---------------------------------------------------------------------------------------------
// The record, the ACF snapshot and the reading
// ---------------------------------------------------------------------------------------------

/// A JavaScript integer above zero (`Number.isInteger(v) && v > 0`).
fn positive_integer(value: &Value) -> Option<u64> {
    if let Some(n) = value.as_u64() {
        return (n > 0).then_some(n);
    }
    let f = value.as_f64()?;
    (f.is_finite() && f.fract() == 0.0 && f > 0.0 && f <= u64::MAX as f64).then_some(f as u64)
}

/// A stored pending-adoption record (`PendingAdoptionRecord`), validated.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingRecord {
    /// The Steam client pid that was running when GameLib finished writing the install; `None` when Steam
    /// was not running then (or its probe failed): a pid-less record (G-90.4-2).
    pub steam_pid: Option<u64>,
    pub manifest_path: String,
    /// The ACF as GameLib wrote it: `{mtimeMs, content, stateFlags, buildid}`, plus `rustReadFailed` when
    /// the parse was refused.
    pub baseline: Value,
    /// `recordedAt` as stored (a number), 0 when absent.
    pub recorded_at: Value,
}

impl PendingRecord {
    /// `parsePendingAdoption`: `None` unless the value is a well-formed record. The baseline keeps
    /// `{mtimeMs, content, stateFlags, buildid}` and `rustReadFailed` when stored, so a record read and
    /// written back is not thinned (90.5-05, todo 25). A record without `stateFlags` (a number or null) or
    /// `buildid` (a string) is malformed: no migration reads an older shape (D-05), and [`read_pending`]
    /// clears it.
    pub fn parse(value: &Value) -> Option<PendingRecord> {
        let obj = value.as_object()?;
        // `steamPid` must be present: null (a pid-less record) or a positive integer.
        let steam_pid = match obj.get("steamPid")? {
            Value::Null => None,
            other => Some(positive_integer(other)?),
        };
        let manifest_path = obj.get("manifestPath")?.as_str()?.to_string();
        let baseline = obj.get("baseline")?.as_object()?;
        let content = baseline.get("content")?.as_str()?;
        let mtime = baseline.get("mtimeMs")?;
        if !mtime.is_number() {
            return None;
        }
        let state_flags = baseline.get("stateFlags")?;
        if !(state_flags.is_number() || state_flags.is_null()) {
            return None;
        }
        let buildid = baseline.get("buildid")?.as_str()?;
        let mut kept = json!({
            "mtimeMs": mtime,
            "content": content,
            "stateFlags": state_flags,
            "buildid": buildid,
        });
        if baseline.get("rustReadFailed") == Some(&Value::Bool(true)) {
            kept["rustReadFailed"] = json!(true);
        }
        let recorded_at = match obj.get("recordedAt") {
            Some(n @ Value::Number(_)) => n.clone(),
            _ => json!(0),
        };
        Some(PendingRecord {
            steam_pid,
            manifest_path,
            baseline: kept,
            recorded_at,
        })
    }

    /// A record to write: GameLib's snapshot of the ACF it wrote, taken now.
    pub fn candidate(
        steam_pid: Option<u64>,
        manifest_path: &str,
        baseline: &AcfSnapshot,
        recorded_at_ms: u64,
    ) -> PendingRecord {
        PendingRecord {
            steam_pid,
            manifest_path: manifest_path.to_string(),
            baseline: baseline.to_json(),
            recorded_at: json!(recorded_at_ms),
        }
    }

    pub fn baseline_content(&self) -> &str {
        self.baseline["content"].as_str().unwrap_or_default()
    }

    fn baseline_mtime(&self) -> Option<f64> {
        self.baseline["mtimeMs"].as_f64()
    }

    /// The baseline's `stateFlags`: `None` for a stored null.
    fn baseline_state_flags(&self) -> Option<u64> {
        self.baseline["stateFlags"].as_u64()
    }

    fn baseline_buildid(&self) -> &str {
        self.baseline["buildid"].as_str().unwrap_or_default()
    }

    /// The stored shape.
    pub fn to_json(&self) -> Value {
        json!({
            "steamPid": self.steam_pid,
            "manifestPath": self.manifest_path,
            "baseline": self.baseline,
            "recordedAt": self.recorded_at,
        })
    }

    /// `adoptionWatchArgs`: the watch and read op argument for this record. A pid-less record sends
    /// `steamPid: 0`, the watch's "no recorded pid", so its pid rule is off (the content_log rescan, helper
    /// bit 4 and an ACF rewrite still clear it).
    pub fn watch_args(&self, app_id: &str, install_app_fallback: bool) -> Value {
        json!({
            "appId": app_id,
            "manifestPath": self.manifest_path,
            "baselineContent": self.baseline_content(),
            "recordedAtMs": self.recorded_at,
            "steamPid": self.steam_pid.unwrap_or(0),
            "installAppFallback": install_app_fallback,
        })
    }
}

/// One read of an appmanifest (`AcfSnapshot`): its mtime, its text and the parsed fields.
#[derive(Clone, Debug, PartialEq)]
pub struct AcfSnapshot {
    pub mtime_ms: u64,
    pub content: String,
    pub state_flags: Option<u32>,
    pub buildid: String,
    /// The parse was refused (`rustReadFailed`): the parsed fields are unknown, not "not adopted".
    pub read_failed: bool,
}

impl AcfSnapshot {
    pub fn to_json(&self) -> Value {
        let mut out = json!({
            "mtimeMs": self.mtime_ms,
            "content": self.content,
            "stateFlags": self.state_flags,
            "buildid": self.buildid,
        });
        if self.read_failed {
            out["rustReadFailed"] = json!(true);
        }
        out
    }
}

/// `readAcfSnapshot`: the ACF at `path`, `None` when it cannot be stat'ed or read.
pub fn read_acf_snapshot(ctx: &LaunchCtx, host: &AdoptionHost, path: &str) -> Option<AcfSnapshot> {
    let path = Path::new(path);
    let stat = ctx.files.stat(path)?;
    if !stat.is_file {
        return None;
    }
    let mtime_ms = stat.mtime_ms?;
    let bytes = ctx.files.read(path, ACF_SNAPSHOT_MAX_BYTES).ok()?;
    let content = String::from_utf8_lossy(&bytes).into_owned();
    Some(match host.acf.parse(&bytes) {
        Ok((state_flags, buildid)) => AcfSnapshot {
            mtime_ms,
            content,
            state_flags,
            buildid,
            read_failed: false,
        },
        Err(_) => AcfSnapshot {
            mtime_ms,
            content,
            state_flags: None,
            buildid: String::new(),
            read_failed: true,
        },
    })
}

/// `isSteamAdoptedAcf`: `current` is an ACF Steam itself rewrote (it differs from the baseline GameLib
/// wrote, carries bit 4 and a real buildid). A placeholder (StateFlags 2/18, buildid 0) is not adopted.
/// An ACF whose text, stateFlags and buildid all equal the baseline's and only its mtime moved is a touch,
/// not Steam rewriting it, so it is not adopted either (90.5-05, todo 25).
pub fn is_steam_adopted_acf(record: Option<&PendingRecord>, current: Option<&AcfSnapshot>) -> bool {
    let Some(current) = current else {
        return false;
    };
    let differs = match record {
        None => true,
        Some(r) => {
            current.content != r.baseline_content()
                || (r.baseline_mtime() != Some(current.mtime_ms as f64)
                    && !(r.baseline_state_flags() == current.state_flags.map(u64::from)
                        && r.baseline_buildid() == current.buildid))
        }
    };
    let fully_installed = current.state_flags.is_some_and(|f| f & 4 != 0);
    differs && fully_installed && !current.buildid.is_empty() && current.buildid != "0"
}

/// A `steampoll_adoption_read` reading (`AdoptionReading`).
#[derive(Clone, Debug, PartialEq)]
pub struct AdoptionReading {
    pub adopted: bool,
    pub signed_in: Option<bool>,
    pub steam_running: Option<bool>,
}

impl AdoptionReading {
    /// `isAdoptionReading`: every member present with its type (`null` allowed where the TS allows it),
    /// else `None`.
    pub fn parse(value: &Value) -> Option<AdoptionReading> {
        let obj = value.as_object()?;
        let nullable_bool = |key: &str| -> Option<Option<bool>> {
            match obj.get(key)? {
                Value::Null => Some(None),
                Value::Bool(b) => Some(Some(*b)),
                _ => None,
            }
        };
        let adopted = obj.get("adopted")?.as_bool()?;
        let signed_in = nullable_bool("signedIn")?;
        let steam_running = nullable_bool("steamRunning")?;
        match obj.get("helperState")? {
            Value::Null | Value::Number(_) => {}
            _ => return None,
        }
        match obj.get("evidence")? {
            Value::Null | Value::String(_) => {}
            _ => return None,
        }
        Some(AdoptionReading {
            adopted,
            signed_in,
            steam_running,
        })
    }
}

/// `readPendingAdoption`: the valid stored record of `app_id`, or `None`. A stored value that does not
/// parse is cleared on this first read (90.5-05, todo 24): nothing can use it, and left stored it sat there
/// forever. The recorded TypeScript left it stored.
pub fn read_pending(ctx: &LaunchCtx, app_id: &str) -> Option<PendingRecord> {
    let stored = ctx.store.pending_adoption(app_id)?;
    let parsed = PendingRecord::parse(&stored);
    if parsed.is_none() {
        // Only the value that was read: a valid record stored since is not this one's to delete.
        match ctx
            .store
            .clear_pending_adoption_if_unchanged(app_id, &stored)
        {
            Ok(true) => {
                log::info!("[Steam] cleared a malformed pending adoption record for {app_id}")
            }
            Ok(false) => {}
            Err(e) => log::warn!("[Steam] could not clear pending adoption for {app_id}: {e}"),
        }
    }
    parsed
}

/// `isSteamExperimentalInstallAppEnabled`: macOS only, the `steamExperimentalInstallApp` setting `true`.
pub fn install_app_enabled(ctx: &LaunchCtx) -> bool {
    ctx.platform == "darwin"
        && ctx
            .store
            .global_settings()
            .and_then(|s| s.get("steamExperimentalInstallApp").cloned())
            == Some(Value::Bool(true))
}

/// `readSteamAdoption`: one reading, `None` when it cannot be read (rejected or malformed, D-10). A reply
/// that does not parse is logged as malformed, as a rejection is.
pub fn read_adoption(
    ctx: &LaunchCtx,
    app_id: &str,
    record: &PendingRecord,
) -> Option<AdoptionReading> {
    match ctx.poll.op(
        ADOPTION_READ,
        record.watch_args(app_id, install_app_enabled(ctx)),
    ) {
        Ok(reply) => {
            let reading = AdoptionReading::parse(&reply);
            if reading.is_none() {
                log::warn!(
                    "[Steam] adoption reading for {app_id} did not parse ({ADOPTION_READ}); treating it as unreadable"
                );
            }
            reading
        }
        Err(e) => {
            log::warn!("[Steam] adoption read failed for {app_id} ({ADOPTION_READ}): {e}");
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The Play-time decision
// ---------------------------------------------------------------------------------------------

/// `PlayAdoptionDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayDecision {
    Launch,
    ClearAndLaunch,
    Restart,
    /// The ACF could not be read: whether Steam adopted it is unknown; launch plainly, keep the record.
    Unknown,
    /// Steam runs signed out (D-03): bring it forward, keep the record.
    OpenSteam,
}

/// `decidePlayAdoption`. The reading decides when there is one (adopted or Steam not running clears, a
/// signed-out Steam opens Steam, anything else restarts). With none (D-10): Steam not running clears; on
/// macOS a Steam that is not the recorded one clears (every live Steam, for a pid-less record); an
/// unreadable ACF is unknown; an ACF Steam rewrote clears; else restart.
///
/// A stopped Steam answers `ClearAndLaunch` because Play's launch URL starts Steam, and a starting Steam
/// loads the install folder: the rule by which Restart Steam now's stopped branch
/// ([`start_steam_for_pending_record`]) clears the record when it starts Steam. A quit keeps the record
/// (G-90.4-2); it is an action that starts Steam that clears it, not "a stopped Steam means no record".
pub fn decide_play_adoption(
    record: Option<&PendingRecord>,
    platform: &str,
    reading: Option<&AdoptionReading>,
    current_pid: Option<u64>,
    current_acf: Option<&AcfSnapshot>,
) -> PlayDecision {
    let Some(record) = record else {
        return PlayDecision::Launch;
    };
    if let Some(reading) = reading {
        if reading.adopted || reading.steam_running == Some(false) {
            return PlayDecision::ClearAndLaunch;
        }
        if reading.signed_in == Some(false) {
            return PlayDecision::OpenSteam;
        }
        return PlayDecision::Restart;
    }
    let Some(pid) = current_pid else {
        return PlayDecision::ClearAndLaunch;
    };
    if platform == "darwin" && record.steam_pid != Some(pid) {
        return PlayDecision::ClearAndLaunch;
    }
    if current_acf.is_some_and(|a| a.read_failed) {
        return PlayDecision::Unknown;
    }
    if is_steam_adopted_acf(Some(record), current_acf) {
        return PlayDecision::ClearAndLaunch;
    }
    PlayDecision::Restart
}

// ---------------------------------------------------------------------------------------------
// The Steam client process
// ---------------------------------------------------------------------------------------------

/// `parseInt(line.trim(), 10)` over each line, kept when a positive integer.
fn parse_pgrep_lines_lenient(stdout: &str) -> Vec<u64> {
    stdout
        .split('\n')
        .filter_map(|line| {
            let line = line.trim();
            let (sign, rest) = match line.strip_prefix('-') {
                Some(rest) => (-1i8, rest),
                None => (1, line.strip_prefix('+').unwrap_or(line)),
            };
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            let n: u64 = digits.parse().ok()?;
            (sign > 0 && n > 0).then_some(n)
        })
        .collect()
}

/// `parsePgrepPids`: whole-line digits only.
pub fn parse_pgrep_pids(stdout: &str) -> Vec<u64> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|l| l.parse::<u64>().ok())
        .filter(|&pid| pid > 0 && pid < (1u64 << 53))
        .collect()
}

/// `parseTasklistSteamPids`: the `"steam.exe","<pid>"` CSV rows.
pub fn parse_tasklist_steam_pids(stdout: &str) -> Vec<u64> {
    stdout
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let head = line.get(..12)?;
            if !head.eq_ignore_ascii_case("\"steam.exe\",") {
                return None;
            }
            let rest = line[12..].strip_prefix('"')?;
            let end = rest.find('"')?;
            let digits = &rest[..end];
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits.parse::<u64>().ok().filter(|&pid| pid > 0)
        })
        .collect()
}

/// Why a Steam-process probe has no answer (90.2-41). The two kinds read differently in the log (the
/// cause); the quit wait counts both toward [`RESTART_PROBE_FAILURE_LIMIT`] (90.5-05, todo 27).
#[derive(Clone, Debug, PartialEq, Eq)]
enum ProbeError {
    /// No exit code and not timed out: the helper never ran (the spawner refused it, a thread would not
    /// start). The text is a fixed reason, never the probe's output.
    CouldNotRun(String),
    /// The probe ran and failed: a timeout or an exit code other than 0 and 1.
    Failed(String),
}

impl ProbeError {
    fn cause(&self) -> &str {
        match self {
            ProbeError::CouldNotRun(cause) | ProbeError::Failed(cause) => cause,
        }
    }
}

/// The reason a helper that did not run reports: only the spawner's own fixed `steamlaunch:...` words
/// are repeated, never any other text a helper wrote (T-90.2-72).
fn fixed_reason(stderr: &str) -> &str {
    let reason = stderr.trim();
    let fixed = reason.strip_prefix("steamlaunch:").is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() <= 48
            && rest.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    });
    if fixed {
        reason
    } else {
        "no exit code"
    }
}

/// The macOS `pgrep -x steam_osx`: `Ok(pids)` (empty when none runs), `Err` on a timeout, a code other
/// than 0 and 1, or a probe that could not run.
fn mac_pgrep(ctx: &LaunchCtx) -> Result<Vec<u64>, ProbeError> {
    let out = ctx.spawner.spawn(SpawnRequest::helper_output(
        "steam-pgrep",
        vec![
            "/usr/bin/pgrep".to_string(),
            "-x".to_string(),
            "steam_osx".to_string(),
        ],
        MAC_PGREP_TIMEOUT,
    ));
    if out.timed_out {
        return Err(ProbeError::Failed("pgrep timed out".to_string()));
    }
    match out.code {
        Some(0) => Ok(parse_pgrep_lines_lenient(&out.stdout)),
        Some(1) => Ok(Vec::new()),
        None => Err(ProbeError::CouldNotRun(format!(
            "pgrep could not run: {}",
            fixed_reason(&out.stderr)
        ))),
        other => Err(ProbeError::Failed(format!("pgrep exited {other:?}"))),
    }
}

/// Whether the macOS Steam client runs now: `Some` from one `pgrep`, `None` when it could not be told
/// (a failed probe is never read as "not running"). The follow asks it to drop a log-only claim whose
/// Steam is gone (90.5 WR-04).
pub(crate) fn mac_steam_running(ctx: &LaunchCtx) -> Option<bool> {
    mac_pgrep(ctx).ok().map(|pids| !pids.is_empty())
}

/// `listSteamClientPids` (Windows and Linux): `None` when the list is unknown.
pub fn list_steam_client_pids(ctx: &LaunchCtx, host: &AdoptionHost) -> Option<Vec<u64>> {
    let (argv, win) = match ctx.platform {
        "win32" => (
            vec![
                windows_system32_path(host.system_root.as_deref(), &["tasklist.exe"]),
                "/FI".to_string(),
                "IMAGENAME eq steam.exe".to_string(),
                "/FO".to_string(),
                "CSV".to_string(),
                "/NH".to_string(),
            ],
            true,
        ),
        "darwin" => (
            vec![
                "/usr/bin/pgrep".to_string(),
                "-x".to_string(),
                "steam_osx".to_string(),
            ],
            false,
        ),
        _ => (
            vec!["pgrep".to_string(), "-x".to_string(), "steam".to_string()],
            false,
        ),
    };
    let out = ctx.spawner.spawn(SpawnRequest::helper_output(
        "steam-client-probe",
        argv,
        CLIENT_PROBE_TIMEOUT,
    ));
    if out.timed_out {
        return None;
    }
    if win {
        // tasklist exits 0 whether or not anything matched.
        return (out.code == Some(0)).then(|| parse_tasklist_steam_pids(&out.stdout));
    }
    match out.code {
        Some(1) => Some(Vec::new()),
        Some(0) => Some(parse_pgrep_pids(&out.stdout)),
        _ => None,
    }
}

/// `probeSteamPid`: the running Steam client's lowest pid, `Ok(None)` when it is not running, `Err` when
/// the probe failed (callers read that as unknown).
pub fn probe_steam_pid(ctx: &LaunchCtx, host: &AdoptionHost) -> Result<Option<u64>, String> {
    if ctx.platform == "darwin" {
        return mac_pgrep(ctx)
            .map(|pids| pids.into_iter().min())
            .map_err(|e| e.cause().to_string());
    }
    list_steam_client_pids(ctx, host)
        .map(|pids| pids.into_iter().min())
        .ok_or_else(|| "Steam client process list unknown".to_string())
}

/// `isSteamRunning` of the restart deps: macOS `pgrep` (an error is `Err`); elsewhere an unknown list
/// counts as running, so a failed probe never relaunches early.
fn steam_running(ctx: &LaunchCtx, host: &AdoptionHost) -> Result<bool, ProbeError> {
    if ctx.platform == "darwin" {
        return mac_pgrep(ctx).map(|pids| !pids.is_empty());
    }
    Ok(list_steam_client_pids(ctx, host).is_none_or(|pids| !pids.is_empty()))
}

/// A `steam:` URL opened in the background, through the one helper Play uses (90.5 IN-03): a detached
/// `open -g` that exits non-zero launched nothing even with an empty `stderr`. A failure is logged there.
fn open_in_background(ctx: &LaunchCtx, url: &str) {
    let _ = crate::play::open_in_background(ctx, url);
}

// ---------------------------------------------------------------------------------------------
// The page status
// ---------------------------------------------------------------------------------------------

/// `SteamAdoptionStatus`: whether a valid record is pending, the last signed-in reading (D-03) and the
/// last reading of whether Steam runs (G-90.4-2; `Some(false)` only when a watch or install-end reading
/// said it does not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdoptionStatus {
    pub pending: bool,
    pub steam_signed_in: Option<bool>,
    pub steam_running: Option<bool>,
}

impl AdoptionStatus {
    pub const NOT_PENDING: AdoptionStatus = AdoptionStatus {
        pending: false,
        steam_signed_in: None,
        steam_running: None,
    };

    pub fn to_json(self) -> Value {
        json!({
            "pending": self.pending,
            "steamSignedIn": self.steam_signed_in,
            "steamRunning": self.steam_running,
        })
    }
}

fn status_of(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str) -> AdoptionStatus {
    AdoptionStatus {
        pending: read_pending(ctx, app_id).is_some(),
        steam_signed_in: host.state.signed_in(app_id).flatten(),
        steam_running: host.state.steam_running(app_id),
    }
}

/// The `steamAdoptionStatus` channel (`answerSteamAdoptionStatus`): a bad appId answers "not pending".
pub fn adoption_status(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str) -> AdoptionStatus {
    if !is_steam_app_id_arg(app_id) {
        return AdoptionStatus::NOT_PENDING;
    }
    status_of(ctx, host, app_id)
}

/// `pushSteamAdoptionStatus` (D-07): the page status once, with a strictly increasing seq. Called after
/// every record write and clear and every signed-in or Steam-running change.
pub fn push_status(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str) {
    let status = status_of(ctx, host, app_id);
    let seq = host.state.next_push_seq();
    ctx.frontend.emit(
        ADOPTION_STATUS_CHANGED,
        json!([{
            "appName": app_id,
            "pending": status.pending,
            "steamSignedIn": status.steam_signed_in,
            "steamRunning": status.steam_running,
            "seq": seq,
        }]),
    );
}

/// `noteAdoptionSignedIn` (D-03, G-90.4-2): stores both readings (signed in, Steam running) and pushes
/// the page status once.
pub fn note_reading(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    signed_in: Option<bool>,
    steam_running: Option<bool>,
) {
    host.state.set_reading(app_id, signed_in, steam_running);
    push_status(ctx, host, app_id);
}

fn clear_record(ctx: &LaunchCtx, app_id: &str) {
    if let Err(e) = ctx.store.clear_pending_adoption(app_id) {
        log::warn!("[Steam] could not clear pending adoption for {app_id}: {e}");
    }
}

/// Why a pending-adoption record was cleared: one cause per call site of [`clear_and_unwatch`] and
/// [`clear_and_push`] (90.2-33, G-90.2-4-ADOPT: a record vanished live and the log could not say which path
/// took it). The word is what gamelib.log carries; it names a path, never an account or a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearCause {
    /// The adoption watch reported `adopted` ([`on_adoption_state`]).
    AdoptedByWatch,
    /// The boot re-watch found the record's manifest gone ([`boot_rewatch`], T-81-07).
    ManifestGoneAtBoot,
    /// Restart Steam now relaunched Steam ([`restart_now`]).
    RestartNowRelaunched,
    /// Play's decision cleared the record: Steam adopted it, or is not running (the launch starts Steam,
    /// which loads the install), or is a Steam other than the recorded one, or rewrote the ACF
    /// ([`play_gate`]).
    PlayFoundAdopted,
    /// Play restarted Steam and relaunched the game ([`play_gate`]).
    PlayRelaunched,
    /// Steam adopted the install through InstallApp at install end ([`adoption_tail`]).
    InstallAppAdopted,
    /// Steam had already adopted the install at install end ([`adoption_tail`]).
    AdoptedAtInstallEnd,
}

impl ClearCause {
    pub fn as_str(self) -> &'static str {
        match self {
            ClearCause::AdoptedByWatch => "adopted-by-watch",
            ClearCause::ManifestGoneAtBoot => "manifest-gone-at-boot",
            ClearCause::RestartNowRelaunched => "restart-now-relaunched",
            ClearCause::PlayFoundAdopted => "play-found-adopted",
            ClearCause::PlayRelaunched => "play-relaunched",
            ClearCause::InstallAppAdopted => "installapp-adopted",
            ClearCause::AdoptedAtInstallEnd => "adopted-at-install-end",
        }
    }
}

/// The first half of `clearAndUnwatchPendingAdoption`: says why (INFO, `cause`), clears the record, drops
/// its signed-in note and pushes the page status once (the note goes away on its own). It leaves the poll
/// crate's watch alone: [`on_adoption_state`] uses it because the poll crate has already removed the watch
/// it is reporting (90.4-01).
pub fn clear_and_push(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str, cause: ClearCause) {
    log::info!(
        "[Steam] pending adoption for {app_id} cleared: {}",
        cause.as_str()
    );
    clear_record(ctx, app_id);
    host.state.forget_reading(app_id);
    push_status(ctx, host, app_id);
}

/// `clearAndUnwatchPendingAdoption`: [`clear_and_push`], then unwatches the app (a failure is logged).
pub fn clear_and_unwatch(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str, cause: ClearCause) {
    clear_and_push(ctx, host, app_id, cause);
    if let Err(e) = ctx.poll.op(ADOPTION_UNWATCH, json!({ "appId": app_id })) {
        log::warn!("[Steam] adoption unwatch failed for {app_id} ({ADOPTION_UNWATCH}): {e}");
    }
}

/// [`clear_and_unwatch`] only when the store holds a record for `app_id`; otherwise says so (INFO) and does
/// nothing, so no unwatch and no page status are sent for an app that has neither. Presence is the raw
/// stored value (`pending_adoption(..).is_some()`), deliberately not [`read_pending`]: that answers `None`
/// for a stored value that fails validation, and a guard built on it would leave such a value in the store
/// for good (T-90.4-01).
fn clear_if_recorded(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str, cause: ClearCause) {
    if ctx.store.pending_adoption(app_id).is_some() {
        clear_and_unwatch(ctx, host, app_id, cause);
    } else {
        log::info!(
            "[Steam] no pending adoption for {app_id} to clear ({})",
            cause.as_str()
        );
    }
}

/// Registers one record with the poll crate's watch; `true` when it accepted (a refusal is logged, D-10).
fn watch_record(ctx: &LaunchCtx, app_id: &str, record: &PendingRecord) -> bool {
    match ctx.poll.op(
        ADOPTION_WATCH,
        record.watch_args(app_id, install_app_enabled(ctx)),
    ) {
        Ok(_) => true,
        Err(e) => {
            log::warn!("[Steam] adoption watch failed for {app_id} ({ADOPTION_WATCH}): {e}");
            false
        }
    }
}

/// `recordAndWatchPendingAdoption`: writes the record, pushes the page status, then registers it with the
/// steampoll adoption watch (in process). `reading` (the one-shot reading the caller took) seeds the
/// signed-in and Steam-running notes before the push, so the page never shows the restart variant for a
/// signed-out Steam, and the first push already knows whether Steam runs, while the watch's first reading
/// is in flight. The record stays when the watch refuses. Its event comes
/// back through [`on_adoption_state`].
pub fn watch_pending(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    record: &PendingRecord,
    reading: Option<&AdoptionReading>,
) {
    let _work = ctx.register("steam-adoption-watch");
    if let Some(reading) = reading {
        host.state
            .set_reading(app_id, reading.signed_in, reading.steam_running);
    }
    if let Err(e) = ctx.store.record_pending_adoption(app_id, record.to_json()) {
        log::warn!("[Steam] could not record pending adoption for {app_id}: {e}");
    }
    push_status(ctx, host, app_id);
    watch_record(ctx, app_id, record);
}

/// The adoption watch's event (`steamAdoptionState`, `{appId, adopted, signedIn, steamRunning}`), handled
/// in process as `registerSteamAdoptionStateListener` did: a payload that is not exactly those four
/// members (`signedIn` and `steamRunning` a boolean or null) is dropped, the old three-member frame
/// included; adopted clears the record and pushes the page status (no unwatch: the poll crate removed its
/// own entry as it emitted adopted, and only for its own version, so a second unwatch from here could
/// drop a replacement watch for the same app; the recorded TypeScript sent one anyway); otherwise both
/// readings are noted and the page status pushed.
pub fn on_adoption_state(ctx: &LaunchCtx, host: &AdoptionHost, payload: &Value) {
    let Some(obj) = payload.as_object() else {
        return;
    };
    if obj.len() != 4 {
        return;
    }
    let Some(app_id) = obj.get("appId").and_then(Value::as_str) else {
        return;
    };
    if !is_steam_app_id_arg(app_id) {
        return;
    }
    let Some(adopted) = obj.get("adopted").and_then(Value::as_bool) else {
        return;
    };
    let signed_in = match obj.get("signedIn") {
        Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        _ => return,
    };
    let steam_running = match obj.get("steamRunning") {
        Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        _ => return,
    };
    if adopted {
        clear_and_push(ctx, host, app_id, ClearCause::AdoptedByWatch);
        log::info!("steamAdoptionState appId={app_id} adopted");
    } else {
        note_reading(ctx, host, app_id, signed_in, steam_running);
    }
}

// ---------------------------------------------------------------------------------------------
// Boot: re-watch the stored records, migrate an older build's restart holds
// ---------------------------------------------------------------------------------------------

/// `resumeAdoptionWatches`: one bounded pass over the stored records (the poll crate's watch list is in
/// memory). A record whose manifest is gone is cleared instead (T-81-07); an invalid entry is skipped.
/// Answers how many were watched; never waits on Steam.
pub fn boot_rewatch(ctx: &LaunchCtx, host: &AdoptionHost) -> usize {
    let _work = ctx.register("steam-adoption-boot");
    let mut keys = ctx
        .store
        .keys(crate::ports::LaunchStoreName::PendingAdoption);
    keys.sort();
    let mut watched = 0;
    for app_id in keys {
        let Some(record) = read_pending(ctx, &app_id) else {
            continue;
        };
        if ctx.files.stat(Path::new(&record.manifest_path)).is_none() {
            clear_and_unwatch(ctx, host, &app_id, ClearCause::ManifestGoneAtBoot);
            continue;
        }
        if watch_record(ctx, &app_id, &record) {
            watched += 1;
        }
    }
    watched
}

/// What became of one drained hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoldMigration {
    Migrated,
    AcfGone,
    AlreadyAdopted,
    /// A lookup failed: nothing was learned and the old store must stay.
    Unevaluated,
}

impl HoldMigration {
    fn as_str(self) -> &'static str {
        match self {
            HoldMigration::Migrated => "migrated",
            HoldMigration::AcfGone => "acf-gone",
            HoldMigration::AlreadyAdopted => "already-adopted",
            HoldMigration::Unevaluated => "unevaluated",
        }
    }
}

/// A drained hold (`DrainedHold`): `(appId, steamPid, recordedAtMs)`.
fn drained_hold(value: &Value) -> Option<(String, u64, Value)> {
    let app_id = value.get("appId")?.as_str()?.to_string();
    let steam_pid = positive_integer(value.get("steamPid")?)?;
    let recorded = value.get("recordedAtMs")?;
    if !recorded.as_f64().is_some_and(f64::is_finite) {
        return None;
    }
    Some((app_id, steam_pid, recorded.clone()))
}

fn migrate_one_hold(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    (app_id, steam_pid, recorded_at): &(String, u64, Value),
    steamapps_dirs: &[String],
) -> HoldMigration {
    let found = gamelib_steamfiles::library::find_acf(steamapps_dirs, app_id);
    let Some(dir) = found.steamapps_dir.filter(|_| found.found) else {
        return HoldMigration::AcfGone;
    };
    let manifest_path = Path::new(&dir)
        .join(format!("appmanifest_{app_id}.acf"))
        .to_string_lossy()
        .into_owned();
    let Some(snapshot) = read_acf_snapshot(ctx, host, &manifest_path) else {
        return HoldMigration::AcfGone;
    };
    if snapshot.read_failed {
        return HoldMigration::Unevaluated;
    }
    let candidate = PendingRecord {
        steam_pid: Some(*steam_pid),
        manifest_path,
        baseline: snapshot.to_json(),
        recorded_at: recorded_at.clone(),
    };
    // The migrated baseline is the current ACF, so a Steam that already adopted it would make Play
    // restart a Steam that has nothing to adopt (RESEARCH Pitfall 5).
    let reading = read_adoption(ctx, app_id, &candidate);
    if reading.as_ref().is_some_and(|r| r.adopted) {
        return HoldMigration::AlreadyAdopted;
    }
    watch_pending(ctx, host, app_id, &candidate, reading.as_ref());
    HoldMigration::Migrated
}

/// `migrateRestartHolds` (D-12, D-13): turns the restart holds an older build persisted into watched
/// records, then discards the old store. A failed drain or a malformed reply leaves it; a hold whose
/// lookup failed leaves it for the next boot. Never quits, signals or launches Steam. Answers the
/// records written.
pub fn boot_migrate(ctx: &LaunchCtx, host: &AdoptionHost) -> usize {
    let _work = ctx.register("steam-adoption-boot");
    let drained = match ctx.poll.op(HOLD_DRAIN, Value::Null) {
        Ok(drained) => drained,
        Err(e) => {
            log::warn!("[Steam] restart-hold drain failed ({HOLD_DRAIN}): {e}");
            return 0;
        }
    };
    let Some(drained) = drained.as_array() else {
        log::warn!("[Steam] restart-hold drain answered a malformed reply; the old store stays");
        return 0;
    };
    let holds: Vec<_> = drained.iter().filter_map(drained_hold).collect();
    let mut steamapps_dirs: Option<Vec<String>> = None;
    let mut written = 0;
    let mut complete = true;
    for hold in &holds {
        if steamapps_dirs.is_none() {
            // Strict: a library list that cannot be read must not read as "the ACF is gone".
            steamapps_dirs = host.libraries.steam_libraries().ok().map(|libs| {
                libs.iter()
                    .map(|lib| {
                        Path::new(lib)
                            .join("steamapps")
                            .to_string_lossy()
                            .into_owned()
                    })
                    .collect()
            });
        }
        let outcome = match &steamapps_dirs {
            Some(dirs) => migrate_one_hold(ctx, host, hold, dirs),
            None => HoldMigration::Unevaluated,
        };
        log::info!(
            "[Steam] restart-hold migration {}: {}",
            hold.0,
            outcome.as_str()
        );
        match outcome {
            HoldMigration::Migrated => written += 1,
            HoldMigration::Unevaluated => complete = false,
            _ => {}
        }
    }
    if !complete {
        return written;
    }
    if let Err(e) = ctx.poll.op(HOLD_DISCARD, Value::Null) {
        log::warn!("[Steam] restart-hold discard failed ({HOLD_DISCARD}): {e}");
    }
    written
}

// ---------------------------------------------------------------------------------------------
// The restart
// ---------------------------------------------------------------------------------------------

/// What a restart did (`RestartResult`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestartResult {
    Relaunched,
    GameRunning,
    SteamBusy,
    QuitTimeout,
    /// The quit wait ended because the Steam-process probe could not run
    /// [`RESTART_PROBE_FAILURE_LIMIT`] times in a row (90.2-41, 90.5-05): nothing was relaunched. The user is told
    /// the existing quit-timeout notice (D-15); only gamelib.log names the real cause.
    ProbeFailed,
    /// The quit wait was cut short by exit: nothing was relaunched and nobody is told.
    Cancelled,
}

impl RestartResult {
    /// The word gamelib.log prints for this result: the refusal's own word, except that a probe failure
    /// is `probe-failed` where the renderer is told `quit-timeout`.
    fn log_word(self) -> &'static str {
        match self {
            RestartResult::ProbeFailed => "probe-failed",
            other => Refusal::of(other).map_or("none", Refusal::as_str),
        }
    }
}

/// The three refusals the user is told about (D-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    GameRunning,
    SteamBusy,
    QuitTimeout,
}

impl Refusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Refusal::GameRunning => "game-running",
            Refusal::SteamBusy => "steam-busy",
            Refusal::QuitTimeout => "quit-timeout",
        }
    }

    /// The closed notice kind the renderer maps to the `gamelib:steam.adoptRestart.*` copy.
    pub fn notice_kind(self) -> &'static str {
        match self {
            Refusal::GameRunning => "adopt-restart-game-running",
            Refusal::SteamBusy => "adopt-restart-busy",
            Refusal::QuitTimeout => "adopt-restart-quit-timeout",
        }
    }

    fn of(result: RestartResult) -> Option<Refusal> {
        match result {
            RestartResult::GameRunning => Some(Refusal::GameRunning),
            RestartResult::SteamBusy => Some(Refusal::SteamBusy),
            RestartResult::QuitTimeout | RestartResult::ProbeFailed => Some(Refusal::QuitTimeout),
            RestartResult::Relaunched | RestartResult::Cancelled => None,
        }
    }
}

/// How Steam comes back after the quit.
enum Relaunch {
    /// Steam itself, in front (Restart Steam now, the 1026 edge).
    OpenMain,
    /// The game, in the background (the Play gate).
    RunGame(String),
}

fn relaunch(ctx: &LaunchCtx, how: &Relaunch) {
    match how {
        Relaunch::OpenMain => {
            if let Err(e) = ctx.opener.open(STEAM_OPEN_MAIN) {
                log::warn!("[Steam] could not open Steam: {e}");
            }
        }
        Relaunch::RunGame(url) => open_in_background(ctx, url),
    }
}

/// Ruling 5: a game running in Steam, or a bridged session GameLib launched. The owner's bridge-session
/// set first (a read that cannot be slow), then the Mac running-appId read. `true` refuses; an owner or a
/// poll read that cannot say refuses too.
fn game_running(ctx: &LaunchCtx, app_id: &str) -> bool {
    match ctx.owner.running_bridged_app_id() {
        Ok(0) => {}
        Ok(bridged) => {
            log::info!(
                "[Steam] bridged session for game {bridged} is active; it counts as a game running in Steam"
            );
            return true;
        }
        Err(e) => {
            log::warn!(
                "[Steam] not restarting Steam for {app_id}: the bridged-session read failed ({e})"
            );
            return true;
        }
    }
    // WR-03: a failed read fails closed, like the bridged-session read above and a malformed reply below.
    // The TS read a failure as idle; that is a deliberate delta, because Ruling 5 is to never quit Steam
    // under a running game.
    let running = match ctx.poll.op(READ_RUNNING_APP_ID, json!({ "strict": false })) {
        Ok(running) => running,
        Err(e) => {
            log::warn!(
                "[Steam] not restarting Steam for {app_id}: the running-app read failed ({e})"
            );
            return true;
        }
    };
    let idle = running.as_f64() == Some(0.0);
    if !idle {
        log::warn!("[Steam] not restarting Steam for {app_id}: game {running} is running");
    }
    !idle
}

/// Restarting Steam mid go-offline wrap would bring it online and kick GameLib's CM session (macOS only).
fn offline_wrap_owed(ctx: &LaunchCtx) -> bool {
    ctx.platform == "darwin"
        && ctx
            .files
            .stat(&ctx.paths.app_folder.join(MAC_STEAM_OFFLINE_OWED_FILE))
            .is_some()
}

fn send_status(ctx: &LaunchCtx, app_id: &str, status: &str) {
    let payload = json!({ "appName": app_id, "runner": "steam", "status": status });
    ctx.frontend
        .emit(GAME_STATUS_UPDATE, Value::Array(vec![payload.clone()]));
    ctx.frontend.bus(GAME_STATUS_UPDATE, payload);
}

/// The D-05 refusals, in the TS order: a game running in Steam (or a bridged session), then an owed wrap.
fn refusal_before_quit(ctx: &LaunchCtx, app_id: &str) -> Option<RestartResult> {
    if game_running(ctx, app_id) {
        return Some(RestartResult::GameRunning);
    }
    if offline_wrap_owed(ctx) {
        log::warn!("[Steam] not restarting Steam for {app_id}: a go-offline wrap is owed");
        return Some(RestartResult::SteamBusy);
    }
    None
}

/// `restartSteamForAdoption`: quits Steam gracefully (`steam://exit`), waits up to 30 s for it to exit,
/// then relaunches. Never signals Steam. `statuses` sends `steam-starting` first and `done` at the end
/// (every way out); the 1026 edge sends neither, since the install poll owns that game's status.
fn restart_steam(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    statuses: bool,
    how: &Relaunch,
) -> RestartResult {
    if let Some(refused) = refusal_before_quit(ctx, app_id) {
        return refused;
    }
    let started = ctx.clock.now_ms();
    let elapsed = || ctx.clock.now_ms().saturating_sub(started);
    if statuses {
        send_status(ctx, app_id, "steam-starting");
    }
    open_in_background(ctx, STEAM_EXIT);
    log::info!("[Steam] fired steam://exit to adopt {app_id} on restart");

    let bound = RESTART_QUIT_TIMEOUT.as_millis() as u64;
    let mut outcome = RestartResult::QuitTimeout;
    let mut failed_streak = 0u32;
    let mut probe_error_logged = false;
    let mut last_cause = String::new();
    while elapsed() < bound {
        if !ctx.clock.sleep(RESTART_POLL) {
            log::warn!("[Steam] restart for {app_id} stopped: GameLib is exiting");
            outcome = RestartResult::Cancelled;
            break;
        }
        // A probe that fails is never read as "Steam quit". Each failure, whether the helper could not run
        // or ran and failed, is said once and counted; RESTART_PROBE_FAILURE_LIMIT in a row ends the wait
        // instead of polling silently for the whole bound.
        match steam_running(ctx, host) {
            Ok(false) => {
                outcome = RestartResult::Relaunched;
                break;
            }
            Ok(true) => failed_streak = 0,
            Err(e) => {
                if !probe_error_logged {
                    probe_error_logged = true;
                    log::warn!(
                        "[Steam] the Steam probe failed while waiting for Steam to quit for {app_id}: {}",
                        e.cause()
                    );
                }
                failed_streak += 1;
                last_cause = e.cause().to_string();
                if failed_streak >= RESTART_PROBE_FAILURE_LIMIT {
                    outcome = RestartResult::ProbeFailed;
                    break;
                }
            }
        }
    }
    match outcome {
        RestartResult::Relaunched => {
            log::info!(
                "[Steam] Steam exited after {} ms; relaunching {app_id}",
                elapsed()
            );
            relaunch(ctx, how);
        }
        RestartResult::QuitTimeout => log::warn!(
            "[Steam] Steam did not quit within {} ms; not relaunching {app_id}",
            elapsed()
        ),
        RestartResult::ProbeFailed => log::warn!(
            "[Steam] could not tell whether Steam quit for {app_id} (probe-failed: {last_cause}, {failed_streak} probes); not relaunching"
        ),
        _ => {}
    }
    if statuses {
        // Steam launches skip the launch callback, so nothing else ever sends 'done'.
        send_status(ctx, app_id, "done");
    }
    outcome
}

/// `startSteamForWaitingInstall`: Steam is not running at the 1026 edge; the same refusals in the same
/// order, then the relaunch alone (a URL sent to a stopped Steam starts it, and a quit wait would only
/// time out).
fn start_steam_for_waiting_install(ctx: &LaunchCtx, app_id: &str) -> RestartResult {
    if let Some(refused) = refusal_before_quit(ctx, app_id) {
        return refused;
    }
    log::info!(
        "[Steam] Steam is not running; starting it for {app_id} at the 1026 handoff (no pending adoption record)"
    );
    relaunch(ctx, &Relaunch::OpenMain);
    RestartResult::Relaunched
}

/// Steam is not running and a pending record is stored (Restart Steam now): the same refusals in the same
/// order, then the relaunch alone. A pending record survives a Steam quit on every OS (G-90.4-2), and the
/// install end records one with Steam stopped, so this branch is the normal path after a quit, not a race
/// guard. Starting Steam is what adopts, so the record clears on the relaunch. A quit URL sent to a stopped Steam can start it only to quit it, and the
/// wait would find nothing to wait for. Sends the two statuses `restart_steam` sends with `statuses = true`,
/// because Steam launches skip the launch callback and nothing else ever sends `done`.
fn start_steam_for_pending_record(ctx: &LaunchCtx, app_id: &str) -> RestartResult {
    if let Some(refused) = refusal_before_quit(ctx, app_id) {
        return refused;
    }
    send_status(ctx, app_id, "steam-starting");
    log::info!(
        "[Steam] Steam is not running; starting it for {app_id} to adopt its pending record (no quit needed)"
    );
    relaunch(ctx, &Relaunch::OpenMain);
    send_status(ctx, app_id, "done");
    RestartResult::Relaunched
}

/// `pushAdoptRestartRefusal`: the in-app notice for a refused restart, with its closed kind.
fn push_refusal(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    refusal: Refusal,
    launch_without_steam: bool,
) {
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let seq = host.notice_seq.next(ctx, app_id);
    ctx.frontend.emit(
        STEAM_REQUEST_NOTICE,
        json!([{
            "appId": app_id,
            "title": title,
            "kind": refusal.notice_kind(),
            "launchWithoutSteam": launch_without_steam,
            "seq": seq,
        }]),
    );
}

/// Logs `said` at `level` with what the store holds for `app_id` right now: "pending adoption kept" only when
/// a read-back finds the record, else a WARN that it is gone (90.2-33, G-90.2-4-ADOPT: the first run's log
/// claimed a record the store did not hold). Every "kept" line goes through here, after the work that could
/// have changed the store.
fn log_with_record(ctx: &LaunchCtx, app_id: &str, level: log::Level, said: &str) {
    if read_pending(ctx, app_id).is_some() {
        log::log!(level, "{said}; pending adoption kept");
    } else {
        log::warn!("{said}; pending adoption for {app_id} is gone");
    }
}

/// What Restart Steam now answered (`SteamAdoptionRestartOutcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartNowOutcome {
    Relaunched,
    Refused(Refusal),
    /// No record, and not the GameLib 1026 waiting edge: nothing to do.
    NoRecord,
    /// Another press's restart is in flight; this press joined it.
    InProgress,
    Error,
}

impl RestartNowOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            RestartNowOutcome::Relaunched => "relaunched",
            RestartNowOutcome::Refused(r) => r.as_str(),
            RestartNowOutcome::NoRecord => "no-record",
            RestartNowOutcome::InProgress => "in-progress",
            RestartNowOutcome::Error => "error",
        }
    }
}

/// `hasGameLibInstallPoll`: the poll crate lists a GameLib-owned (not delegated) install poll for
/// `app_id`, the backend's own evidence that a no-record press came from the 1026 edge. A refusal or a
/// malformed answer is `false` (fail closed: do nothing).
fn has_gamelib_install_poll(ctx: &LaunchCtx, app_id: &str) -> bool {
    match ctx.poll.op(POLL_STATUS, Value::Null) {
        Ok(status) => status
            .get("installs")
            .and_then(Value::as_array)
            .is_some_and(|installs| {
                installs.iter().any(|i| {
                    i.get("appId").and_then(Value::as_str) == Some(app_id)
                        && i.get("delegatedToSteamClient") != Some(&Value::Bool(true))
                })
            }),
        Err(e) => {
            log::warn!("SteamGame: could not read the install poll status for {app_id}: {e}");
            false
        }
    }
}

/// `runWaitingEdgeRestart`: the no-record press, only at the GameLib 1026 waiting edge. Starts Steam
/// when it is not running, or runs the same graceful restart, and never launches a game.
fn run_waiting_edge_restart(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
) -> RestartNowOutcome {
    if !has_gamelib_install_poll(ctx, app_id) {
        return RestartNowOutcome::NoRecord;
    }
    // A failed probe counts as running, the rule the quit wait uses; it is said, not silent.
    let running = match steam_running(ctx, host) {
        Ok(running) => running,
        Err(e) => {
            log::warn!(
                "SteamGame: Restart Steam now for {app_id} at the 1026 handoff: could not tell whether Steam runs ({}); treating it as running",
                e.cause()
            );
            true
        }
    };
    let outcome = if running {
        restart_steam(ctx, host, app_id, false, &Relaunch::OpenMain)
    } else {
        start_steam_for_waiting_install(ctx, app_id)
    };
    if outcome == RestartResult::Relaunched {
        log::info!(
            "SteamGame: Restart Steam now for {app_id} at the 1026 handoff: Steam relaunched (no pending adoption record)"
        );
        return RestartNowOutcome::Relaunched;
    }
    let Some(refusal) = Refusal::of(outcome) else {
        return RestartNowOutcome::Error;
    };
    log::warn!(
        "SteamGame: Restart Steam now for {app_id} at the 1026 handoff refused ({}); no pending adoption record",
        outcome.log_word()
    );
    push_refusal(ctx, host, app_id, refusal, false);
    RestartNowOutcome::Refused(refusal)
}

/// `runRestartNow` (D-02): only a relaunch clears the record; a refusal shows the notice (without the
/// launch-without-Steam action) and keeps it. The press probes whether Steam runs before anything else,
/// like the 1026-edge press: a quit URL sent to a stopped Steam can start it only to quit it, so a stopped
/// Steam is started directly (the normal path after a quit: a pending record survives a Steam quit,
/// G-90.4-2). A probe that fails is said once and read as running, the quit wait's rule.
fn run_restart_now(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str) -> RestartNowOutcome {
    if read_pending(ctx, app_id).is_none() {
        return run_waiting_edge_restart(ctx, host, app_id);
    }
    let running = match steam_running(ctx, host) {
        Ok(running) => running,
        Err(e) => {
            log::warn!(
                "SteamGame: Restart Steam now for {app_id}: could not tell whether Steam runs ({}); treating it as running",
                e.cause()
            );
            true
        }
    };
    let outcome = if running {
        restart_steam(ctx, host, app_id, true, &Relaunch::OpenMain)
    } else {
        start_steam_for_pending_record(ctx, app_id)
    };
    if outcome == RestartResult::Relaunched {
        clear_and_unwatch(ctx, host, app_id, ClearCause::RestartNowRelaunched);
        return RestartNowOutcome::Relaunched;
    }
    let Some(refusal) = Refusal::of(outcome) else {
        return RestartNowOutcome::Error;
    };
    push_refusal(ctx, host, app_id, refusal, false);
    log_with_record(
        ctx,
        app_id,
        log::Level::Warn,
        &format!(
            "SteamGame: Restart Steam now for {app_id} refused ({})",
            outcome.log_word()
        ),
    );
    RestartNowOutcome::Refused(refusal)
}

/// The `steamAdoptionRestartNow` channel (D-02, `restartSteamNowForAdoption`): quits Steam gracefully,
/// waits, and relaunches Steam itself. Serialised with Play through the shared Steam single flight, so a
/// second press, or a Play pressed meanwhile, joins this restart instead of starting another (probe
/// STM-02-p3d). The flight settles [`restart_flight_value`]. A bad appId answers `error` and does nothing.
pub fn restart_now(ctx: &LaunchCtx, host: &AdoptionHost, app_id: &str) -> RestartNowOutcome {
    if !is_steam_app_id_arg(app_id) {
        return RestartNowOutcome::Error;
    }
    let _work = ctx.register("steam-adoption-restart");
    match ctx.flights.begin(STEAM_RUNNER, app_id) {
        Ok(FlightBegin::Lead(flight)) => {
            // WR-01: a panic in the restart settles the flight on unwind, so a later Play or restart
            // does not join a flight that never settles.
            let mut unwind_guard =
                EndOnDrop::new(ctx.flights.as_ref(), &flight, restart_flight_value());
            let outcome = run_restart_now(ctx, host, app_id);
            ctx.flights.end(&flight, restart_flight_value());
            unwind_guard.disarm();
            outcome
        }
        Ok(FlightBegin::Join(join)) => {
            if let Err(e) = ctx.flights.wait(&join) {
                log::warn!(
                    "SteamGame: Restart Steam now for {app_id}: the joined flight ended: {e}"
                );
            }
            RestartNowOutcome::InProgress
        }
        Err(e) => {
            log::warn!("SteamGame: Restart Steam now for {app_id}: the Steam flight failed: {e}");
            RestartNowOutcome::Error
        }
    }
}

/// The `steamAdoptionOpenSteam` channel (D-03): brings Steam forward. On Windows and Linux the shell
/// raises Steam's window first (a signed-out Steam holds `steam://open/main` until login finishes); a
/// failed raise only logs. A bad appId does nothing.
pub fn open_steam(ctx: &LaunchCtx, app_id: &str) {
    if !is_steam_app_id_arg(app_id) {
        return;
    }
    log::info!("SteamGame: opening Steam from the adoption note");
    if ctx.platform == "win32" || ctx.platform == "linux" {
        match ctx.steam_window.raise() {
            Ok(raised) => log::info!(
                "SteamGame: shell raised the Steam window: {}",
                raised == Value::Bool(true)
            ),
            Err(e) => log::warn!("SteamGame: raising the Steam window failed: {e}"),
        }
    }
    if let Err(e) = ctx.opener.open(STEAM_OPEN_MAIN) {
        log::warn!("steamAdoptionOpenSteam failed appId={app_id}: {e}");
    }
}

// ---------------------------------------------------------------------------------------------
// The Play gate
// ---------------------------------------------------------------------------------------------

/// `PlayGateResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayGate {
    /// The caller goes on with its plain launch.
    Proceed,
    /// Steam was restarted and relaunched the game; the caller starts the launch watch.
    Launched,
    /// Steam was brought forward (signed out); nothing launched.
    OpenedSteam,
    /// The restart was refused and the user told; nothing launched.
    Refused,
}

impl PlayGate {
    pub fn as_str(self) -> &'static str {
        match self {
            PlayGate::Proceed => "proceed",
            PlayGate::Launched => "launched",
            PlayGate::OpenedSteam => "opened-steam",
            PlayGate::Refused => "refused",
        }
    }
}

/// What the pending record and a fresh reading say about `app_id` now, `None` without a record. It changes
/// nothing: Play acts on the answer, and Verify only asks whether the running Steam has the game
/// (quick 261230-t3f; a Steam that has not loaded the install refuses to validate it).
pub fn pending_decision(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
) -> Option<PlayDecision> {
    let record = read_pending(ctx, app_id)?;
    let reading = read_adoption(ctx, app_id, &record);
    // The Steam pid and the ACF are read only when the reading failed (D-10): the decision ignores both
    // whenever a reading exists, so a probe taken first would be a spawn for nothing (90.4-01). A failed
    // probe still reads as Steam not running.
    let (current_pid, current_acf) = match reading {
        Some(_) => (None, None),
        None => (
            probe_steam_pid(ctx, host).ok().flatten(),
            read_acf_snapshot(ctx, host, &record.manifest_path),
        ),
    };
    Some(decide_play_adoption(
        Some(&record),
        ctx.platform,
        reading.as_ref(),
        current_pid,
        current_acf.as_ref(),
    ))
}

/// `gatePlayOnAdoption` (D-14): while a record is pending, Play reads the adoption first (the Steam pid is
/// probed only when that reading cannot be read) and either proceeds, restarts Steam once (graceful quit,
/// bounded wait, `steam://rungameid` relaunch), or, for a signed-out Steam, opens Steam. A refused restart never falls back to a plain launch (an unadopted
/// install opens Steam's install dialog) and keeps the record (D-05). `launch_without_steam` answers
/// whether the direct-launch verdict applies; it is asked only on a refusal, and a failed verdict counts
/// as not applying. A `Launched` caller starts the launch watch (`watchSteamLaunch`).
pub fn play_gate(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    launch_without_steam: &dyn Fn() -> bool,
) -> PlayGate {
    let _work = ctx.register("steam-adoption-play");
    let Some(decision) = pending_decision(ctx, host, app_id) else {
        return PlayGate::Proceed;
    };
    match decision {
        PlayDecision::ClearAndLaunch => {
            clear_and_unwatch(ctx, host, app_id, ClearCause::PlayFoundAdopted);
            PlayGate::Proceed
        }
        PlayDecision::Unknown => {
            // WR-01: never quit Steam on an unread ACF; the record stays.
            log_with_record(
                ctx,
                app_id,
                log::Level::Warn,
                &format!(
                    "SteamGame: Play for {app_id}: manifest unreadable, adoption unknown; launching without a Steam restart"
                ),
            );
            PlayGate::Proceed
        }
        PlayDecision::OpenSteam => {
            log_with_record(
                ctx,
                app_id,
                log::Level::Info,
                &format!(
                    "SteamGame: Play for {app_id}: Steam is running but signed out; opening Steam"
                ),
            );
            // The card says Steam is starting while Steam comes forward, as Restart does (90.5-05, todo 26).
            send_status(ctx, app_id, "steam-starting");
            if let Err(e) = ctx.opener.open(STEAM_OPEN_MAIN) {
                log::warn!("SteamGame: Play for {app_id}: could not open Steam: {e}");
            }
            send_done(ctx, app_id);
            PlayGate::OpenedSteam
        }
        PlayDecision::Launch => PlayGate::Proceed,
        PlayDecision::Restart => {
            if !is_numeric_app_id(app_id) {
                return PlayGate::Refused;
            }
            let url = crate::play::launch_url(
                format!("steam://rungameid/{app_id}"),
                app_id,
                &crate::user_args::read_or_none(ctx, app_id),
            );
            let outcome = restart_steam(ctx, host, app_id, true, &Relaunch::RunGame(url));
            if outcome == RestartResult::Relaunched {
                clear_and_unwatch(ctx, host, app_id, ClearCause::PlayRelaunched);
                return PlayGate::Launched;
            }
            let Some(refusal) = Refusal::of(outcome) else {
                return PlayGate::Refused;
            };
            let direct = launch_without_steam();
            push_refusal(ctx, host, app_id, refusal, direct);
            log_with_record(
                ctx,
                app_id,
                log::Level::Warn,
                &format!(
                    "SteamGame: Play for {app_id} not launched ({})",
                    outcome.log_word()
                ),
            );
            PlayGate::Refused
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The install route's adoption tail and the unadopted native uninstall
// ---------------------------------------------------------------------------------------------

/// `parseInstallAppOutcome`: `true` only for `{kind: 'ok', folderIndex: <number>}`. The reason a
/// non-ok outcome was not used, for the log.
fn install_app_ok(reply: &Result<Value, String>) -> Result<(), String> {
    let Ok(reply) = reply else {
        return Err("unreadable-reply".to_string());
    };
    match reply.get("kind").and_then(Value::as_str) {
        Some("ok") if reply.get("folderIndex").is_some_and(Value::is_number) => Ok(()),
        Some("unavailable") => Err(reply
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("unreadable-reply")
            .to_string()),
        Some("error") if reply.get("code").is_some_and(Value::is_number) => {
            Err(format!("EAppUpdateError {}", reply["code"]))
        }
        _ => Err("unreadable-reply".to_string()),
    }
}

/// `adoptionTail` (Phase 81 D-14): after GameLib's own native depot download finished with a manifest.
/// With Steam running, the macOS InstallApp setting first asks Steam to adopt the install directly; a
/// non-ok outcome falls through. Then the one-shot reading: adopted writes no record, otherwise the
/// record is written and watched (the only place one is written), whether Steam runs or not. A pending
/// record survives a Steam quit (G-90.4-2), so an install that finishes with Steam stopped is one Steam has
/// not loaded either: the record is pid-less ([`PendingRecord::steam_pid`] `None`), the reading seeds
/// `steamRunning` false for the page's stopped-Steam note, and the write replaces any stored value. Only
/// an action that starts Steam (Play, Restart Steam now) or real evidence clears it. The clears here
/// unwatch and push the page status only when a record is stored ([`clear_if_recorded`]): this tail is the
/// only writer of records, so no record means no watch to drop (a watch left behind by a failed record
/// write in [`watch_pending`] is logged there and tolerated by [`on_adoption_state`]). Answers whether
/// Steam owns the install now: the install route starts its poll with `isNativeHandoff = !adopted`.
pub fn adoption_tail(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    manifest_path: &str,
) -> bool {
    let _work = ctx.register("steam-adoption-tail");
    let pid = probe_steam_pid(ctx, host).ok().flatten();
    let mut steam_adopted = false;
    if pid.is_some() && install_app_enabled(ctx) {
        let library = Path::new(manifest_path)
            .parent()
            .and_then(Path::parent)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let reply = ctx.install.helper_request(json!({
            "kind": "install",
            "appId": app_id,
            "libraryPath": library,
        }));
        match install_app_ok(&reply) {
            Ok(()) => {
                steam_adopted = true;
                clear_if_recorded(ctx, host, app_id, ClearCause::InstallAppAdopted);
                log::info!(
                    "SteamGame: Steam adopted appId {app_id} via InstallApp without a restart"
                );
            }
            Err(why) => log::warn!(
                "SteamGame: InstallApp adoption of {app_id} not used ({why}) — recording restart-on-Play instead"
            ),
        }
    }
    if steam_adopted {
        // Steam already knows the install; nothing to record (Phase 81 D-11).
    } else {
        match read_acf_snapshot(ctx, host, manifest_path) {
            Some(baseline) => {
                let candidate =
                    PendingRecord::candidate(pid, manifest_path, &baseline, ctx.clock.now_ms());
                let reading = read_adoption(ctx, app_id, &candidate);
                log::info!(
                    "SteamGame: adoption reading for {app_id} at install end: {}",
                    match &reading {
                        None => "unavailable".to_string(),
                        Some(r) => format!("signedIn {:?}", r.signed_in),
                    }
                );
                if reading.as_ref().is_some_and(|r| r.adopted) {
                    steam_adopted = true;
                    clear_if_recorded(ctx, host, app_id, ClearCause::AdoptedAtInstallEnd);
                    log::info!(
                        "SteamGame: Steam already adopted appId {app_id} at install end; no restart-on-Play record"
                    );
                } else {
                    watch_pending(ctx, host, app_id, &candidate, reading.as_ref());
                    let running = match pid {
                        Some(pid) => format!("Steam pid {pid}"),
                        None => "Steam not running".to_string(),
                    };
                    log::info!(
                        "SteamGame: recorded pending Steam adoption for {app_id} ({running})"
                    );
                }
            }
            None => log::warn!(
                "SteamGame: no manifest at the handoff path; not recording pending adoption for {app_id}"
            ),
        }
    }
    steam_adopted
}

/// `path.resolve` without a cwd: `.` and `..` folded lexically.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `parseExecReply`: the reply narrowed to its `ExecResult` (unreadable or refused:
/// `{stdout: '', stderr, error, failed: true}`), and whether it asked for the record to be cleared.
fn parse_exec_reply(reply: Result<Value, String>) -> (Value, bool) {
    let failed = || {
        json!({
            "stdout": "",
            "stderr": UNREADABLE_EXEC,
            "error": UNREADABLE_EXEC,
            "failed": true,
        })
    };
    let Ok(Value::Object(reply)) = reply else {
        return (failed(), false);
    };
    let string = |k: &str| reply.get(k).and_then(Value::as_str).map(str::to_string);
    let optional_string = |k: &str| reply.get(k).is_none_or(Value::is_string);
    let (Some(stdout), Some(stderr)) = (string("stdout"), string("stderr")) else {
        return (failed(), false);
    };
    if !optional_string("fullCommand")
        || !optional_string("error")
        || EXEC_FLAGS
            .iter()
            .any(|f| !reply.get(*f).is_none_or(Value::is_boolean))
    {
        return (failed(), false);
    }
    let mut out = Map::new();
    out.insert("stdout".to_string(), json!(stdout));
    out.insert("stderr".to_string(), json!(stderr));
    for key in ["fullCommand", "error"] {
        if let Some(v) = reply.get(key) {
            out.insert(key.to_string(), v.clone());
        }
    }
    let mut clear = false;
    for flag in EXEC_FLAGS {
        if let Some(v) = reply.get(flag) {
            if flag == "clearPendingAdoption" {
                clear = *v == Value::Bool(true);
            } else {
                out.insert(flag.to_string(), v.clone());
            }
        }
    }
    (Value::Object(out), clear)
}

/// `uninstallNative`: the native terminal (`steaminstall_uninstall_native`) in `mode` with the removal
/// inputs only the route holds. When the reply asks (`clearPendingAdoption`), the record is deleted, its
/// signed-in note dropped and the page status pushed; the install crate already stopped the watch, so it
/// is not unwatched again. Answers the narrowed result.
pub fn uninstall_native(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    mode: &str,
    inputs: Map<String, Value>,
) -> Value {
    let mut args = Map::new();
    args.insert("appId".to_string(), json!(app_id));
    args.insert("mode".to_string(), json!(mode));
    args.extend(inputs);
    let (result, clear) = parse_exec_reply(ctx.install.uninstall_native(Value::Object(args)));
    if clear {
        clear_record(ctx, app_id);
        host.state.forget_reading(app_id);
        push_status(ctx, host, app_id);
    }
    result
}

/// `uninstallUnadoptedNativeDirectly`: a GameLib native install the running Steam never adopted ignores
/// `steam://uninstall`, so GameLib removes it itself, in the caller's `mode`: `direct` on macOS,
/// `gamelib` (with its running-game check) on Windows and Linux. Gate: the Play decision is `restart` or
/// `open-steam`, the native ACF reads `installed` with an install path, and the record's manifest is the
/// one next to that install. Anything else answers `None`: the route delegates. `roots` are the native
/// poll roots; `removal_inputs` builds the rest of the terminal's inputs, asked only when removing. With
/// Steam stopped the decision is `ClearAndLaunch`, so the uninstall delegates to `steam://uninstall`,
/// which starts Steam (and Steam loads the install first); a record that survived a quit does not change
/// that.
pub fn uninstall_unadopted(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    roots: &Value,
    mode: &str,
    removal_inputs: &dyn Fn() -> Map<String, Value>,
) -> Option<Value> {
    let record = read_pending(ctx, app_id)?;
    let current_pid = probe_steam_pid(ctx, host).ok().flatten();
    let reading = read_adoption(ctx, app_id, &record);
    let current_acf = match reading {
        Some(_) => None,
        None => read_acf_snapshot(ctx, host, &record.manifest_path),
    };
    let decision = decide_play_adoption(
        Some(&record),
        ctx.platform,
        reading.as_ref(),
        current_pid,
        current_acf.as_ref(),
    );
    // A signed-out Steam cannot act on steam://uninstall either.
    if decision != PlayDecision::Restart && decision != PlayDecision::OpenSteam {
        return None;
    }
    let acf = match ctx.poll.op(
        ACF_READ_STATE,
        json!({ "roots": roots, "appId": app_id, "source": "native" }),
    ) {
        Ok(acf) => acf,
        Err(e) => {
            log::warn!(
                "SteamLibraryManager: readAcfState({app_id}, 'native') could not read manifests, state unknown: {e}"
            );
            return None;
        }
    };
    let install_path = acf.get("installPath").and_then(Value::as_str).unwrap_or("");
    if acf.get("state").and_then(Value::as_str) != Some("installed") || install_path.is_empty() {
        return None;
    }
    // The ACF the decision was made about must be the one that gets deleted.
    let expected = lexical(&Path::new(install_path).join("..").join(".."))
        .join(format!("appmanifest_{app_id}.acf"));
    if lexical(Path::new(&record.manifest_path)) != expected {
        log::warn!(
            "SteamGame: pending-adoption manifest is not the native manifest for appId {app_id} — delegating uninstall"
        );
        return None;
    }
    log::info!(
        "SteamGame: running Steam never adopted the GameLib install of appId {app_id} — removing it in mode {mode} instead of steam://uninstall"
    );
    Some(uninstall_native(ctx, host, app_id, mode, removal_inputs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACF: &str =
        "\"AppState\"\n{\n\t\"appid\"\t\t\"900200\"\n\t\"StateFlags\"\t\t\"1026\"\n}\n";

    fn record() -> PendingRecord {
        PendingRecord::parse(&json!({
            "steamPid": 4242,
            "manifestPath": "/x/steamapps/appmanifest_900200.acf",
            "baseline": { "mtimeMs": 1000, "content": ACF, "stateFlags": 1026, "buildid": "0" },
            "recordedAt": 5,
        }))
        .expect("a valid record")
    }

    /// A record written with Steam stopped: no Steam pid (G-90.4-2).
    fn pidless_record() -> PendingRecord {
        PendingRecord::parse(&json!({
            "steamPid": null,
            "manifestPath": "/x/steamapps/appmanifest_900200.acf",
            "baseline": { "mtimeMs": 1000, "content": ACF, "stateFlags": 1026, "buildid": "0" },
            "recordedAt": 5,
        }))
        .expect("a valid pid-less record")
    }

    fn snapshot(content: &str, mtime_ms: u64, flags: Option<u32>, buildid: &str) -> AcfSnapshot {
        AcfSnapshot {
            mtime_ms,
            content: content.to_string(),
            state_flags: flags,
            buildid: buildid.to_string(),
            read_failed: false,
        }
    }

    fn reading(adopted: bool, signed_in: Option<bool>, running: Option<bool>) -> AdoptionReading {
        AdoptionReading {
            adopted,
            signed_in,
            steam_running: running,
        }
    }

    #[test]
    fn adoption_state_keeps_both_readings_and_forgets_them_together() {
        let state = AdoptionState::new();
        assert_eq!(state.signed_in("900200"), None);
        assert_eq!(state.steam_running("900200"), None);
        state.set_reading("900200", Some(true), Some(false));
        assert_eq!(state.signed_in("900200"), Some(Some(true)));
        assert_eq!(state.steam_running("900200"), Some(false));
        // A signed-in note alone leaves whether Steam runs as it was.
        state.set_signed_in("900200", None);
        assert_eq!(state.signed_in("900200"), Some(None));
        assert_eq!(state.steam_running("900200"), Some(false));
        // Another app's reading is its own.
        state.set_reading("1", None, None);
        assert_eq!(state.steam_running("1"), None);
        assert_eq!(state.steam_running("900200"), Some(false));
        state.forget_reading("900200");
        assert_eq!(state.signed_in("900200"), None);
        assert_eq!(state.steam_running("900200"), None);
        assert_eq!(state.signed_in("1"), Some(None));
    }

    #[test]
    fn adoption_record_validation_matches_parse_pending_adoption() {
        let r = record();
        assert_eq!(r.steam_pid, Some(4242));
        // The read keeps the baseline's mtime, text, stateFlags and buildid.
        assert_eq!(
            r.baseline,
            json!({ "mtimeMs": 1000, "content": ACF, "stateFlags": 1026, "buildid": "0" })
        );
        assert_eq!(r.recorded_at, json!(5));
        assert!(
            PendingRecord::parse(&json!({ "steamPid": "4242", "manifestPath": "/m" })).is_none()
        );
        assert!(PendingRecord::parse(&json!({
            "steamPid": 0, "manifestPath": "/m", "baseline": { "mtimeMs": 1, "content": "", "stateFlags": 4, "buildid": "9" }
        }))
        .is_none());
        assert!(PendingRecord::parse(&json!({
            "steamPid": 4.5, "manifestPath": "/m", "baseline": { "mtimeMs": 1, "content": "", "stateFlags": 4, "buildid": "9" }
        }))
        .is_none());
        let no_time = PendingRecord::parse(&json!({
            "steamPid": 7.0, "manifestPath": "/m", "baseline": { "mtimeMs": 1, "content": "", "stateFlags": 4, "buildid": "9" }
        }))
        .expect("an integral float pid is an integer");
        assert_eq!(no_time.steam_pid, Some(7));
        assert_eq!(no_time.recorded_at, json!(0));
        // G-90.4-2: a pid-less record (Steam was not running at install end) is valid; null round-trips.
        let baseline = json!({ "mtimeMs": 1, "content": "", "stateFlags": null, "buildid": "" });
        let pidless = PendingRecord::parse(&json!({
            "steamPid": null, "manifestPath": "/m", "baseline": baseline
        }))
        .expect("a null pid is a pid-less record");
        assert_eq!(pidless.steam_pid, None);
        assert_eq!(pidless.to_json()["steamPid"], Value::Null);
        assert_eq!(pidless.watch_args("1", false)["steamPid"], json!(0));
        // An absent member is still rejected.
        assert!(
            PendingRecord::parse(&json!({ "manifestPath": "/m", "baseline": baseline })).is_none()
        );
    }

    #[test]
    fn adoption_reading_requires_every_member() {
        let full = json!({
            "adopted": false, "signedIn": null, "steamRunning": true, "helperState": null, "evidence": null
        });
        assert_eq!(
            AdoptionReading::parse(&full),
            Some(reading(false, None, Some(true)))
        );
        assert!(AdoptionReading::parse(&json!({ "adopted": "yes" })).is_none());
        let mut missing = full.clone();
        missing.as_object_mut().map(|m| m.remove("evidence"));
        assert!(AdoptionReading::parse(&missing).is_none());
    }

    #[test]
    fn adoption_acf_rewritten_needs_a_change_bit_four_and_a_real_buildid() {
        let r = record();
        assert!(is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot("new", 1000, Some(4), "100"))
        ));
        assert!(is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot(ACF, 2000, Some(4), "100"))
        ));
        assert!(!is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot(ACF, 1000, Some(4), "100"))
        ));
        assert!(!is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot("new", 1000, Some(1026), "100"))
        ));
        assert!(!is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot("new", 1000, Some(4), "0"))
        ));
        assert!(!is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot("new", 1000, None, "100"))
        ));
        assert!(!is_steam_adopted_acf(Some(&r), None));
    }

    #[test]
    fn adoption_acf_with_only_its_mtime_changed_is_a_touch_not_adoption() {
        // The baseline is GameLib's own StateFlags-4 write with a real buildid.
        let r = PendingRecord::parse(&json!({
            "steamPid": 4242,
            "manifestPath": "/x/steamapps/appmanifest_900200.acf",
            "baseline": { "mtimeMs": 1000, "content": ACF, "stateFlags": 4, "buildid": "100" },
            "recordedAt": 5,
        }))
        .expect("a valid record");
        // Same text, same stateFlags and buildid, later mtime: a touch.
        assert!(!is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot(ACF, 2000, Some(4), "100"))
        ));
        // A different buildid with the same text is Steam's rewrite.
        assert!(is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot(ACF, 2000, Some(4), "101"))
        ));
        // Different text is adopted as before, whatever the mtime.
        assert!(is_steam_adopted_acf(
            Some(&r),
            Some(&snapshot("new", 1000, Some(4), "100"))
        ));
    }

    #[test]
    fn adoption_play_decision_follows_the_reading_then_the_fallback_rules() {
        let r = record();
        let d = |reading: Option<&AdoptionReading>, pid, acf: Option<&AcfSnapshot>, platform| {
            decide_play_adoption(Some(&r), platform, reading, pid, acf)
        };
        assert_eq!(
            decide_play_adoption(None, "darwin", None, Some(1), None),
            PlayDecision::Launch
        );
        assert_eq!(
            d(Some(&reading(true, None, None)), None, None, "darwin"),
            PlayDecision::ClearAndLaunch
        );
        assert_eq!(
            d(
                Some(&reading(false, Some(true), Some(false))),
                None,
                None,
                "darwin"
            ),
            PlayDecision::ClearAndLaunch
        );
        assert_eq!(
            d(
                Some(&reading(false, Some(false), Some(true))),
                None,
                None,
                "darwin"
            ),
            PlayDecision::OpenSteam
        );
        assert_eq!(
            d(Some(&reading(false, None, None)), None, None, "darwin"),
            PlayDecision::Restart
        );
        assert_eq!(d(None, None, None, "darwin"), PlayDecision::ClearAndLaunch);
        assert_eq!(
            d(None, Some(5151), None, "darwin"),
            PlayDecision::ClearAndLaunch
        );
        // Off macOS a pid change is not evidence.
        assert_eq!(d(None, Some(5151), None, "linux"), PlayDecision::Restart);
        let failed = AcfSnapshot {
            read_failed: true,
            ..snapshot(ACF, 1000, None, "")
        };
        assert_eq!(
            d(None, Some(4242), Some(&failed), "darwin"),
            PlayDecision::Unknown
        );
        let rewritten = snapshot("new", 1000, Some(4), "100");
        assert_eq!(
            d(None, Some(4242), Some(&rewritten), "darwin"),
            PlayDecision::ClearAndLaunch
        );
        assert_eq!(d(None, Some(4242), None, "darwin"), PlayDecision::Restart);
    }

    #[test]
    fn adoption_play_decision_for_a_pid_less_record_clears_when_steam_starts_or_differs() {
        let r = pidless_record();
        let d = |reading: Option<&AdoptionReading>, pid, platform| {
            decide_play_adoption(Some(&r), platform, reading, pid, None)
        };
        // No reading, a live Steam on macOS: any live Steam is not the (absent) recorded one.
        assert_eq!(d(None, Some(5151), "darwin"), PlayDecision::ClearAndLaunch);
        // No reading, no live Steam: the launch starts Steam, which loads the install folder.
        assert_eq!(d(None, None, "darwin"), PlayDecision::ClearAndLaunch);
        // Off macOS a pid is not evidence either way.
        assert_eq!(d(None, Some(5151), "linux"), PlayDecision::Restart);
        // A reading that says Steam is stopped: the launch starts Steam.
        assert_eq!(
            d(Some(&reading(false, None, Some(false))), None, "darwin"),
            PlayDecision::ClearAndLaunch
        );
    }

    #[test]
    fn adoption_process_listings_parse_as_the_typescript_did() {
        assert_eq!(
            parse_pgrep_lines_lenient("4242\n17x\n-3\n\n0\n"),
            vec![4242, 17]
        );
        assert_eq!(parse_pgrep_pids("4242\n17x\n 9 \n"), vec![4242, 9]);
        assert_eq!(
            parse_tasklist_steam_pids(
                "\"steam.exe\",\"4242\",\"Console\",\"1\",\"10 K\"\r\n\"STEAM.EXE\",\"7\",\"x\"\r\n\"other.exe\",\"1\"\r\n"
            ),
            vec![4242, 7]
        );
    }

    #[test]
    fn adoption_app_id_arguments_and_exec_replies_are_narrowed() {
        assert!(is_steam_app_id_arg("900200"));
        assert!(!is_steam_app_id_arg("12345678901"));
        assert!(!is_steam_app_id_arg("../440"));
        assert!(!is_steam_app_id_arg(""));
        let (out, clear) = parse_exec_reply(Ok(json!({
            "stdout": "", "stderr": "", "clearPendingAdoption": true, "refused": false
        })));
        assert!(clear);
        assert_eq!(out, json!({ "stdout": "", "stderr": "", "refused": false }));
        let (out, clear) = parse_exec_reply(Err("down".to_string()));
        assert!(!clear);
        assert_eq!(out["failed"], json!(true));
        let (out, _) = parse_exec_reply(Ok(json!({ "stdout": "", "stderr": "", "abort": "yes" })));
        assert_eq!(out["failed"], json!(true));
    }

    #[test]
    fn adoption_snapshot_json_marks_a_refused_parse() {
        let s = AcfSnapshot {
            read_failed: true,
            ..snapshot("c", 9, None, "")
        };
        assert_eq!(
            s.to_json(),
            json!({ "mtimeMs": 9, "content": "c", "stateFlags": null, "buildid": "", "rustReadFailed": true })
        );
        assert_eq!(
            SteamfilesAcfParse.parse(ACF.as_bytes()),
            Ok((Some(1026), String::new()))
        );
    }
}
