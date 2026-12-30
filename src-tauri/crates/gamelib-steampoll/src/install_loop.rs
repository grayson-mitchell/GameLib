//! Port of `library/installPolling.ts` and `installStop.ts`: the per-appId install loop, its
//! start / upgrade / stop / cancel surface and the registries TS used to read synchronously (R7).
//!
//! State ownership (plan 15 decision): the polls, the native-in-flight mirror, the bridge-finalized
//! set and the boot re-arm bookkeeping live in [`InstallPolls`], one per process, next to the
//! `Registry` it was built over. The `Registry` keeps owning the task tokens and guards; the
//! [`ActiveInstall`] of an appId lives in `InstallPolls` and carries a generation so a task of a
//! stopped poll can never touch a newer poll registered under the same appId.
//!
//! One tokio task per appId ticks every 3 s with `MissedTickBehavior::Delay` (D-10): a slow tick
//! delays the next one instead of overlapping it. Ticks are integer counters.
//!
//! Per tick (installPolling.ts:225-431): `ticks++`, the `MAX_TICKS` cap, then observe,
//! `install_step`, the InstallApp request the step asks for, `apply_effects`, and the grace /
//! no-activity / manifest-gone rules. There is no restart hold (D-11). The Mac arch follow-up runs
//! off-tick and only when the `installed` apply outcome says `macArchCheck`.
//!
//! Lock discipline: the poll map is locked only for synchronous work, never across an await.
//!
//! Logging rule (T-28-04): appId, kind and counts only.

use crate::acf_state::{read_acf_state, read_acf_update_state, AcfSource, AcfState, PollRoots};
use crate::constants::{
    GRACE_TICKS, MANIFEST_GONE_TICKS, MAX_TICKS, STEAM_REQUEST_NO_ACTIVITY_TICKS, TICK_INTERVAL_MS,
};
use crate::effects::{apply_effects_with, status_update, Effect, LogLevel};
use crate::host::{ApplyOutcome, PollHost, PollRun, PollRunKind, StateSink};
use crate::install_once::{
    install_step, run_mac_arch_followup, wants_mac_arch_probe, windows_live_applies, ActiveInstall,
    HandoffPoll, InstallObservation,
};
use crate::monitor::DownloadMonitor;
use crate::profile::Platform;
use crate::registry::{PollKind, Registry};
use crate::update::{
    is_update_running, request_steam_install_app, AwaitingUpdate, InstallAppRetry,
    SteamInstallAppOutcome,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::time::{interval_at, Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

fn log_line(message: &str) {
    eprintln!("gamelib-steampoll: {message}");
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallAppRetryOpt {
    pub library_path: Option<String>,
    pub attempts: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AwaitingUpdateOpt {
    pub from_build: String,
    pub target_build: Option<String>,
    pub install_app_retry: Option<InstallAppRetryOpt>,
}

/// `PollOptions` (installRoot.ts), every field. There is no hold field (D-11): the removed
/// `macNativeRoute`, `adoptedBySteamClient` and `restoredSteamHold` are rejected by
/// `deny_unknown_fields`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct PollOptions {
    pub interval_ms: Option<u64>,
    pub source: Option<AcfSource>,
    pub is_native_handoff: Option<bool>,
    pub skipped_depots: Option<Vec<String>>,
    pub delegated_to_steam_client: Option<bool>,
    pub awaiting_update: Option<AwaitingUpdateOpt>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartInstallArgs {
    pub app_id: String,
    /// Notification title fallback (the TS start site fills it from libraryState).
    pub title: String,
    pub roots: PollRoots,
    #[serde(default)]
    pub options: PollOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallStatus {
    pub app_id: String,
    pub delegated_to_steam_client: bool,
    pub awaiting_update: bool,
}

/// Everything TS read synchronously from `activePolls`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PollStatus {
    pub installs: Vec<InstallStatus>,
    pub uninstalls: Vec<String>,
}

struct Slot {
    /// The registration id of this poll's task (D-29): the run generation its statuses carry.
    gen: u64,
    /// Fixed when the poll starts: an update poll when it starts watching an update, else an install
    /// poll. An install poll upgraded into an update keeps its kind (the ledger ranks a status only
    /// within its own kind; the others pass), so its run is never replaced mid-way.
    kind: PollRunKind,
    poll: ActiveInstall,
}

#[derive(Default)]
struct Shared {
    polls: Mutex<HashMap<String, Slot>>,
    bridge_finalized: Mutex<HashSet<String>>,
}

fn valid_app_id(app_id: &str) -> bool {
    (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// Every this many ticks an eligible poll restarts a download monitor that is not live
/// (15 s at the 3 s tick): bounds the pgrep cost while Steam is down (80-REVIEW A/WR-09).
pub(crate) const MONITOR_RESTART_TICKS: u32 = 5;

/// quick 261029-sex: the nettop child exists only for macOS native polls that Steam downloads
/// itself.
///
/// Windows delegates the same way (`enableSteamNativeInstall` off) but has no child to start: its
/// live source is [`windows_live_applies`], read in place each tick, one `GetProcessIoCounters`
/// call on steam.exe (`win_live.rs`). Linux delegates too and stays ACF-only, because only macOS
/// and Windows have a measured live source.
fn live_monitor_eligible(platform: Platform, poll: &ActiveInstall) -> bool {
    platform == Platform::Darwin
        && poll.source == AcfSource::Native
        && !poll.handoff.is_native_handoff
}

/// The Windows live source is read for this poll's install arm: a delegated native install poll.
/// Update polls read the same source through [`windows_update_live_active`].
fn windows_live_active(platform: Platform, poll: &ActiveInstall) -> bool {
    windows_live_applies(platform, poll) && poll.awaiting_update.is_none()
}

/// The Windows live source is read for this poll's update arm: a delegated native update poll. The
/// reading itself exists only while the update runs (`is_update_running`).
fn windows_update_live_active(platform: Platform, poll: &ActiveInstall) -> bool {
    windows_live_applies(platform, poll) && poll.awaiting_update.is_some()
}

fn retry_from(o: &InstallAppRetryOpt) -> InstallAppRetry {
    InstallAppRetry {
        library_path: o.library_path.clone(),
        attempts: o.attempts,
        in_flight: false,
        request_tick: 0,
    }
}

fn awaiting_from(o: &AwaitingUpdateOpt, delegated_since_tick: u32) -> AwaitingUpdate {
    let mut a = AwaitingUpdate::new(
        &o.from_build,
        o.target_build.as_deref(),
        delegated_since_tick,
    );
    a.install_app_retry = o.install_app_retry.as_ref().map(retry_from);
    a
}

fn managed_by_steam(app_id: &str) -> Effect {
    status_update(app_id, "installing", Some(("managedBySteam", json!(true))))
}

/// Emits a `Frontend` effect of a poll that holds `run` (D-29): a `gameStatusUpdate` goes through
/// the sink's run ledger, anything else straight to the host.
fn emit(host: &dyn PollHost, sink: &dyn StateSink, run: PollRun, effect: Effect) {
    if let Effect::Frontend { channel, args } = effect {
        crate::effects::emit_frontend(host, sink, Some(run), &channel, args);
    }
}

#[derive(Clone)]
pub struct InstallPolls {
    registry: Registry,
    sink: Arc<dyn StateSink>,
    monitor: Arc<DownloadMonitor>,
    platform: Platform,
    shared: Arc<Shared>,
}

/// Held by an install poll's task. If the task dies by a panic while its slot is still registered and
/// watches an update, the update's `updating` status would never end: this ends it with one `done`
/// and releases the slot (G-90.2-2-HANDOFF). A normal end removes the slot first, so this does nothing.
struct EndsUpdateOnPanic {
    polls: InstallPolls,
    app_id: String,
    gen: u64,
}

impl Drop for EndsUpdateOnPanic {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let run = {
            let mut polls = self.polls.polls();
            match polls.get(&self.app_id) {
                Some(slot) if slot.gen == self.gen && slot.poll.awaiting_update.is_some() => {
                    let run = PollRun {
                        kind: slot.kind,
                        gen: slot.gen,
                    };
                    polls.remove(&self.app_id);
                    Some(run)
                }
                _ => None,
            }
        };
        if let Some(run) = run {
            self.polls.monitor.stop(&self.app_id);
            log_line(&format!(
                "install polling for appId {} died; ending its update status with done",
                self.app_id
            ));
            self.polls
                .emit_status(run, status_update(&self.app_id, "done", None));
        }
    }
}

impl InstallPolls {
    pub fn new(
        registry: Registry,
        sink: Arc<dyn StateSink>,
        monitor: Arc<DownloadMonitor>,
        platform: Platform,
    ) -> Self {
        InstallPolls {
            registry,
            sink,
            monitor,
            platform,
            shared: Arc::new(Shared::default()),
        }
    }

    fn polls(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        lock(&self.shared.polls)
    }

    fn spawn_monitor_start(&self, app_id: &str, roots: PollRoots) {
        let monitor = self.monitor.clone();
        let app_id = app_id.to_string();
        self.registry.spawn(async move {
            monitor.start(&app_id, &roots).await;
        });
    }

    /// `startInstallPolling`: a new poll, or the upgrade of the one already running for the
    /// appId. `Err` only for a bad appId (T-80-46).
    pub fn start_install(&self, args: StartInstallArgs) -> Result<(), String> {
        self.start_install_reporting(args).map(|_| ())
    }

    /// [`Self::start_install`], also reporting whether the appId's poll carries an
    /// `awaitingUpdate` once this call returns. It is read under the same lock as the start or
    /// upgrade, so the answer cannot be lost to a poll that finishes before a separate status
    /// read (80-REVIEW C-WR-03). The sidecar's update hand-off uses it to decide whether the poll
    /// or the download queue owns the terminal `done`.
    pub fn start_install_reporting(&self, args: StartInstallArgs) -> Result<bool, String> {
        if !valid_app_id(&args.app_id) {
            return Err("bad appId".into());
        }
        let StartInstallArgs {
            app_id,
            title,
            roots,
            options: o,
        } = args;
        let mut polls = self.polls();
        if let Some(slot) = polls.get_mut(&app_id) {
            let run = PollRun {
                kind: slot.kind,
                gen: slot.gen,
            };
            self.upgrade(&app_id, run, &mut slot.poll, &o);
            return Ok(slot.poll.awaiting_update.is_some());
        }

        let interval_ms = o.interval_ms.unwrap_or(TICK_INTERVAL_MS).max(1);
        let source = o.source.unwrap_or(AcfSource::Native);
        let is_native_handoff = o.is_native_handoff.unwrap_or(false);
        let delegated = o.delegated_to_steam_client.unwrap_or(false);
        let skipped = o.skipped_depots.clone().unwrap_or_default();
        log_line(&format!(
            "starting install polling for appId {app_id} (interval {interval_ms}ms, source {}, isNativeHandoff {is_native_handoff}, skippedDepots {}, delegatedToSteamClient {delegated})",
            crate::uninstall::source_name(source),
            skipped.len()
        ));

        let mut poll = ActiveInstall::new(&title, roots.clone(), source);
        poll.delegated_to_steam_client = delegated;
        poll.handoff = HandoffPoll {
            is_native_handoff,
            skipped_depots: skipped,
            seen_downloading: false,
            absent_ticks_since_seen: 0,
        };
        poll.awaiting_update = o.awaiting_update.as_ref().map(|a| awaiting_from(a, 0));
        let owns_update = poll.awaiting_update.is_some();

        let eligible = live_monitor_eligible(self.platform, &poll);
        let kind = if owns_update {
            PollRunKind::Update
        } else {
            PollRunKind::Install
        };
        // The run generation is the registration id: one counter across every kind of poll, so the
        // ledger can tell a newer run of an app from a late one (D-29).
        let (token, guard) = self.registry.register(PollKind::Install, &app_id);
        let gen = guard.id();
        polls.insert(app_id.clone(), Slot { gen, kind, poll });
        drop(polls);

        let this = self.clone();
        let task_app = app_id.clone();
        self.registry.spawn(async move {
            let _guard = guard;
            let _ends_update_on_panic = EndsUpdateOnPanic {
                polls: this.clone(),
                app_id: task_app.clone(),
                gen,
            };
            this.run_loop(&task_app, gen, token, Duration::from_millis(interval_ms))
                .await;
        });

        if delegated {
            self.emit_status(PollRun { kind, gen }, managed_by_steam(&app_id));
        }
        if eligible {
            self.spawn_monitor_start(&app_id, roots);
        }
        Ok(owns_update)
    }

    /// The existing-entry branch of `startInstallPolling`: field-by-field upgrade rules.
    fn upgrade(&self, app_id: &str, run: PollRun, poll: &mut ActiveInstall, o: &PollOptions) {
        // Captured before any mutation: an install poll upgraded into an update must not keep
        // the install's write-counter baseline.
        let was_update = poll.awaiting_update.is_some();
        if o.is_native_handoff == Some(true) {
            poll.handoff.is_native_handoff = true;
            // Never discard a non-empty skippedDepots list already on the entry.
            if poll.handoff.skipped_depots.is_empty() {
                if let Some(s) = o.skipped_depots.as_ref().filter(|s| !s.is_empty()) {
                    poll.handoff.skipped_depots = s.clone();
                }
            }
            // quick 261027-g9o: only the handoff call may retarget the source.
            if let Some(src) = o.source.filter(|s| *s != poll.source) {
                log_line(&format!(
                    "switching in-flight install poll for appId {app_id} from source {} to {}",
                    crate::uninstall::source_name(poll.source),
                    crate::uninstall::source_name(src)
                ));
                poll.source = src;
                // Byte counts from one root's ACF are not comparable with another's.
                poll.last_bytes_downloaded = None;
                poll.last_tick_ms = None;
                poll.stalled_ticks = 0;
                poll.handoff.absent_ticks_since_seen = 0;
                // `ticks` is deliberately kept: MAX_TICKS stays an absolute cap.
            }
            log_line(&format!(
                "upgrading in-flight install poll for appId {app_id} to isNativeHandoff"
            ));
        }
        if o.delegated_to_steam_client == Some(true) && !poll.delegated_to_steam_client {
            poll.delegated_to_steam_client = true;
            poll.delegated_since_tick = poll.ticks;
            if let Some(a) = poll.awaiting_update.as_mut() {
                a.delegated_since_tick = poll.ticks;
            }
            self.emit_status(run, managed_by_steam(app_id));
            log_line(&format!(
                "upgrading in-flight install poll for appId {app_id} to delegatedToSteamClient"
            ));
        }
        if let Some(a) = o.awaiting_update.as_ref() {
            poll.awaiting_update = Some(awaiting_from(a, poll.delegated_since_tick));
            log_line(&format!(
                "in-flight poll for appId {app_id} now watches an update"
            ));
        }
        // quick 261029-sex: an upgrade to handoff or a retarget ends eligibility; a delegated
        // native poll gains it. Start is idempotent per appId. A Windows poll that still reads the
        // write counter keeps its baseline (stop would drop it and the percent would restart): an
        // install poll repeat-started as an install, or an update poll repeat-started as an update.
        // An install poll upgraded into an update is stopped and re-baselines at the update's first
        // running tick, and a poll that loses eligibility (handoff, retarget) is stopped.
        if live_monitor_eligible(self.platform, poll) {
            self.spawn_monitor_start(app_id, poll.roots.clone());
        } else if !(windows_live_active(self.platform, poll)
            || (was_update && windows_update_live_active(self.platform, poll)))
        {
            self.monitor.stop(app_id);
        }
    }

    /// `stopInstallPolling`: stops the poll's monitor and task. Idempotent; false when no poll was
    /// running.
    pub fn stop_install(&self, app_id: &str) -> bool {
        let removed = self.polls().remove(app_id);
        if removed.is_none() {
            return false;
        }
        self.finish_slot(app_id);
        self.registry.cancel(PollKind::Install, app_id);
        true
    }

    fn finish_slot(&self, app_id: &str) {
        self.monitor.stop(app_id);
        log_line(&format!("stopped install polling for appId {app_id}"));
    }

    /// The loop's own stop: only acts when the slot is still this task's generation.
    fn finish(&self, app_id: &str, gen: u64) {
        let removed = {
            let mut polls = self.polls();
            if polls.get(app_id).is_some_and(|s| s.gen == gen) {
                polls.remove(app_id)
            } else {
                None
            }
        };
        if removed.is_some() {
            self.finish_slot(app_id);
        }
    }

    /// `cancelDelegatedInstall`: false for no poll or a non-delegated one; otherwise stops it and
    /// emits one `gameStatusUpdate` done.
    pub fn cancel_delegated(&self, app_id: &str) -> bool {
        let Some(run) = self
            .polls()
            .get(app_id)
            .filter(|s| s.poll.delegated_to_steam_client)
            .map(|s| PollRun {
                kind: s.kind,
                gen: s.gen,
            })
        else {
            return false;
        };
        log_line(&format!(
            "Cancel stops GameLib's wait for the Steam-owned install of appId {app_id}; nothing is cancelled inside Steam"
        ));
        self.stop_install(app_id);
        self.emit_status(run, status_update(app_id, "done", None));
        true
    }

    /// A copy of the poll state for `app_id` (diagnostics and tests).
    pub fn snapshot_poll(&self, app_id: &str) -> Option<ActiveInstall> {
        self.polls().get(app_id).map(|s| s.poll.clone())
    }

    /// Installs and uninstall appIds in one snapshot (sorted).
    pub fn status(&self) -> PollStatus {
        let mut installs: Vec<InstallStatus> = self
            .polls()
            .iter()
            .map(|(app_id, s)| InstallStatus {
                app_id: app_id.clone(),
                delegated_to_steam_client: s.poll.delegated_to_steam_client,
                awaiting_update: s.poll.awaiting_update.is_some(),
            })
            .collect();
        installs.sort_by(|a, b| a.app_id.cmp(&b.app_id));
        PollStatus {
            installs,
            uninstalls: self.registry.active_app_ids(PollKind::Uninstall),
        }
    }

    /// TS-pushed mirror of `isBridgeInstallFinalized`, read by the next tick.
    pub fn set_bridge_finalized(&self, app_id: &str, finalized: bool) {
        let mut set = lock(&self.shared.bridge_finalized);
        if finalized {
            set.insert(app_id.to_string());
        } else {
            set.remove(app_id);
        }
    }

    /// Whether the library owner says a native install is in flight for `app_id` (D-26): the owner holds
    /// the flag, the TS pushes tokens, and the poll reads it through the sink on every tick.
    pub fn native_in_flight(&self, app_id: &str) -> bool {
        self.sink.native_in_flight(app_id)
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    /// Kills every live download-monitor child (the shell's exit hook, D-07).
    pub fn stop_all_monitors(&self) {
        self.monitor.stop_all();
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// A `Frontend` effect of the poll that holds `run`, through the sink's run ledger.
    fn emit_status(&self, run: PollRun, effect: Effect) {
        emit(
            self.registry.host().as_ref(),
            self.sink.as_ref(),
            run,
            effect,
        );
    }

    // -----------------------------------------------------------------------------------------
    // Loop
    // -----------------------------------------------------------------------------------------

    async fn run_loop(&self, app_id: &str, gen: u64, token: CancellationToken, period: Duration) {
        // setInterval semantics: the first tick is one period out; Delay never overlaps (D-10).
        let mut ticker = interval_at(Instant::now() + period, period);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut pending_outcome: Option<SteamInstallAppOutcome> = None;
        loop {
            tokio::select! {
                _ = token.cancelled() => break,
                _ = ticker.tick() => {}
            }
            if !self.tick(app_id, gen, &token, &mut pending_outcome).await {
                break;
            }
        }
        // Only the slot goes, and only if it is still this task's.
        let mut polls = self.polls();
        if polls.get(app_id).is_some_and(|s| s.gen == gen) {
            polls.remove(app_id);
            drop(polls);
            self.monitor.stop(app_id);
        }
    }

    async fn apply(
        &self,
        run: PollRun,
        effects: Vec<Effect>,
        title: &mut String,
    ) -> Vec<ApplyOutcome> {
        // 80-REVIEW C-WR-05: read the bridge-finalized marker when the status is emitted, not
        // from the tick's snapshot (quick 261031-ihs reads it at the send site).
        let shared = self.shared.clone();
        let is_finalized = move |app_id: &str| lock(&shared.bridge_finalized).contains(app_id);
        apply_effects_with(
            self.registry.host().as_ref(),
            self.sink.as_ref(),
            Some(run),
            effects,
            title,
            Some(&is_finalized),
        )
        .await
    }

    fn set_title(&self, app_id: &str, gen: u64, title: String) {
        if let Some(s) = self.polls().get_mut(app_id).filter(|s| s.gen == gen) {
            s.poll.title = title;
        }
    }

    /// One tick. Returns false when the loop must end.
    async fn tick(
        &self,
        app_id: &str,
        gen: u64,
        token: &CancellationToken,
        pending_outcome: &mut Option<SteamInstallAppOutcome>,
    ) -> bool {
        let reg = &self.registry;

        // Phase A: count the tick, apply the cap, snapshot what the observation needs.
        struct Snap {
            kind: PollRunKind,
            source: AcfSource,
            roots: PollRoots,
            awaiting: bool,
            title: String,
            restart_monitor: bool,
            windows_live: bool,
            windows_update_live: bool,
        }
        let (snap, cap_stop) = {
            let mut polls = self.polls();
            let Some(slot) = polls.get_mut(app_id).filter(|s| s.gen == gen) else {
                return false;
            };
            let poll = &mut slot.poll;
            poll.ticks += 1;
            let mut cap_stop: Option<bool> = None;
            if poll.ticks >= MAX_TICKS {
                cap_stop = Some(poll.awaiting_update.is_some());
            }
            (
                Snap {
                    kind: slot.kind,
                    source: poll.source,
                    roots: poll.roots.clone(),
                    awaiting: poll.awaiting_update.is_some(),
                    title: poll.title.clone(),
                    restart_monitor: live_monitor_eligible(self.platform, poll)
                        && poll.ticks % MONITOR_RESTART_TICKS == 0,
                    windows_live: windows_live_active(self.platform, poll),
                    windows_update_live: windows_update_live_active(self.platform, poll),
                },
                cap_stop,
            )
        };
        let mut title = snap.title.clone();
        let run = PollRun {
            kind: snap.kind,
            gen,
        };

        if let Some(awaiting) = cap_stop {
            let mut fx = vec![Effect::Log {
                level: LogLevel::Warn,
                message: format!(
                    "install polling for appId {app_id} hit safety cap ({MAX_TICKS} ticks); relying on D-01 focus backstop"
                ),
            }];
            // 74-27 (T-74-92): the update poll always ends with a terminal done.
            if awaiting {
                fx.push(status_update(app_id, "done", None));
            }
            self.finish(app_id, gen);
            self.apply(run, fx, &mut title).await;
            return false;
        }

        // 80-REVIEW A/WR-09: a monitor whose nettop child died (the watched steam_osx exited in
        // a Steam restart) or that never found Steam is restarted, throttled, so live progress
        // comes back once Steam does. Start is idempotent for a live monitor.
        if snap.restart_monitor && !self.monitor.is_live(app_id) {
            self.spawn_monitor_start(app_id, snap.roots.clone());
        }

        // Phase B: observe (no lock held).
        let acf = read_acf_state(&snap.roots, app_id, snap.source);
        let update_fields = if snap.awaiting {
            read_acf_update_state(&snap.roots, app_id, snap.source)
        } else {
            None
        };
        // Windows: the live reading exists only while the ACF says Steam is downloading, so the
        // write counter's baseline is taken at the first downloading observation, not at poll
        // start (Steam writes other things before the download begins).
        let monitor = if snap.windows_live {
            match &acf {
                AcfState::Downloading {
                    bytes_to_download,
                    bytes_to_stage,
                    ..
                } => self
                    .monitor
                    .read_windows(app_id, *bytes_to_stage, *bytes_to_download),
                _ => None,
            }
        } else if snap.windows_update_live {
            // The baseline is the first tick Steam runs the update, not the hand-off: a pending
            // update can wait while Steam writes other things. Bit 4 stays set through an update,
            // so the update fields, not `AcfState`, say when it runs.
            match &update_fields {
                Some(f) if is_update_running(f) => {
                    self.monitor
                        .read_windows(app_id, f.bytes_to_stage, f.bytes_to_download)
                }
                _ => None,
            }
        } else {
            self.monitor.read(app_id)
        };
        let mut obs = InstallObservation {
            acf,
            update_fields,
            monitor,
            now_ms: reg.clock().now_ms(),
            platform: self.platform,
            bridge_finalized: lock(&self.shared.bridge_finalized).contains(app_id),
            install_app_outcome: None,
        };

        // Phase C: step.
        let step = {
            let mut polls = self.polls();
            let Some(slot) = polls.get_mut(app_id).filter(|s| s.gen == gen) else {
                return false;
            };
            if slot.poll.source != snap.source {
                // Retargeted mid-tick: this observation read the old root. Next tick.
                return true;
            }
            // Taken only once the step is sure to run, so a tick that returned early above
            // leaves the outcome for the next one.
            obs.install_app_outcome = pending_outcome.take();
            install_step(app_id, &mut slot.poll, &obs)
        };

        // A poll stopped mid-tick emits nothing further.
        if token.is_cancelled() {
            return false;
        }

        let outcomes = self.apply(run, step.effects, &mut title).await;
        self.set_title(app_id, gen, title.clone());

        if let Some(follow_up) = step.mac_arch {
            if outcomes.iter().any(wants_mac_arch_probe) {
                self.spawn_mac_arch(run, follow_up, title.clone());
            }
        }
        if let Some(req) = step.update {
            let outcome = request_steam_install_app(
                reg.host().as_ref(),
                reg.runner().as_ref(),
                app_id,
                req.library_path.as_deref(),
            )
            .await;
            *pending_outcome = Some(outcome);
        }
        if step.stop {
            self.finish(app_id, gen);
            return false;
        }
        if token.is_cancelled() {
            return false;
        }

        // Phase D: the loop-level stop rules (installPolling.ts grace window).
        let (delegated, seen, absent, ticks, since, awaiting, title) = {
            let polls = self.polls();
            let Some(slot) = polls.get(app_id).filter(|s| s.gen == gen) else {
                return false;
            };
            let p = &slot.poll;
            (
                p.delegated_to_steam_client,
                p.handoff.seen_downloading,
                p.handoff.absent_ticks_since_seen,
                p.ticks,
                p.delegated_since_tick,
                p.awaiting_update.is_some(),
                p.title.clone(),
            )
        };
        if awaiting {
            // An update poll ends itself in the update step; MAX_TICKS above stays the ceiling.
            return true;
        }
        let mut title_cache = title.clone();
        if delegated {
            // quick 261024-exo: Steam owns the download.
            if !seen && ticks.saturating_sub(since) >= STEAM_REQUEST_NO_ACTIVITY_TICKS {
                let mut m = Map::new();
                m.insert("appId".into(), json!(app_id));
                m.insert("title".into(), json!(title));
                m.insert("kind".into(), json!("install-not-started"));
                m.insert("seq".into(), json!(reg.next_notice_seq()));
                let fx = vec![
                    Effect::Log {
                        level: LogLevel::Warn,
                        message: format!(
                            "Steam did not start the install for appId {app_id}: no activity within {STEAM_REQUEST_NO_ACTIVITY_TICKS} ticks (~2 min) of the request; reverting to not installed"
                        ),
                    },
                    status_update(app_id, "done", None),
                    Effect::Frontend {
                        channel: "steamRequestNotice".into(),
                        args: vec![Value::Object(m)],
                    },
                ];
                self.apply(run, fx, &mut title_cache).await;
                self.finish(app_id, gen);
                return false;
            }
            if seen && absent >= MANIFEST_GONE_TICKS {
                let fx = vec![
                    Effect::Log {
                        level: LogLevel::Warn,
                        message: format!(
                            "install polling for appId {app_id} stopped: manifest disappeared after appearing; install cancelled or removed in Steam"
                        ),
                    },
                    status_update(app_id, "done", None),
                ];
                self.apply(run, fx, &mut title_cache).await;
                self.finish(app_id, gen);
                return false;
            }
            return true;
        }
        // Per-tick read of the owner's flag (260822-dkf, D-26): never captured at poll start.
        let in_flight = self.sink.native_in_flight(app_id);
        if !seen && ticks >= GRACE_TICKS && !in_flight {
            let fx = vec![
                Effect::Log {
                    level: LogLevel::Warn,
                    message: format!(
                        "install polling for appId {app_id} stopped after grace window ({GRACE_TICKS} ticks): no manifest detected; user may have cancelled"
                    ),
                },
                status_update(app_id, "done", None),
            ];
            self.apply(run, fx, &mut title_cache).await;
            self.finish(app_id, gen);
            return false;
        }
        if !seen && ticks == GRACE_TICKS && in_flight {
            self.apply(
                run,
                vec![Effect::Log {
                    level: LogLevel::Info,
                    message: format!(
                        "install polling for appId {app_id}: grace window suppressed, native depot download still in flight"
                    ),
                }],
                &mut title_cache,
            )
            .await;
        }
        true
    }

    /// The post-install ground-truth probe, off-tick and fire-and-forget (R6, T-80-44).
    fn spawn_mac_arch(
        &self,
        run: PollRun,
        follow_up: crate::install_once::MacArchFollowUp,
        title: String,
    ) {
        let this = self.clone();
        self.registry.spawn(async move {
            let Some(effect) =
                run_mac_arch_followup(this.registry.runner().as_ref(), this.platform, &follow_up)
                    .await
            else {
                return;
            };
            let mut title = title;
            this.apply(run, vec![effect], &mut title).await;
        });
    }
}
