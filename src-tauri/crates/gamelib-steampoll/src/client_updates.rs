//! The watch of the updates the Steam client runs by itself (quick 261231-gjo), so the Downloads page
//! can list them.
//!
//! Every [`CLIENT_UPDATES_TICK_MS`] it reads the new part of `<steamRoot>/logs/content_log.txt` and
//! then, only for the apps that log names as updating (and those with a row), the manifest of the
//! installed native game and the Steam client's pid.
//!
//! The log is needed beside the manifest: StateFlags 1030 stays on disk while an update runs, while it
//! is paused and after Steam quit in the middle of it, and the running bit (0x100) never reaches the
//! disk. The log says `update started` when an update runs or resumes, `App update changed : None`,
//! `update canceled` or `finished update` when it stops, and `Client version:` at every start of Steam.
//! A row needs both: the log says it runs now, and the manifest of the installed game agrees.
//!
//! It observes only. It is given no poll handle and no helper, it sends no game status and no
//! notification, and its one channel is `steamClientUpdates`: the whole list of rows and the apps that
//! finished since the last one, at every check that has a row and once more when the last row leaves.
//!
//! Logging rule (T-28-04): appId and fixed words only.

use crate::acf_state::{
    is_acf_update_pending, read_acf_state, read_acf_update_state, AcfSource, AcfState,
    AcfUpdateFields, PollRoots,
};
use crate::constants::{
    CLIENT_UPDATES_SETTLE_TICKS, CLIENT_UPDATES_TICK_MS, CLIENT_UPDATES_UNKNOWN_TICKS,
    STATE_FLAG_FULLY_INSTALLED,
};
use crate::events::StateEvent;
use crate::host::StateSink;
use crate::install_loop::MONITOR_RESTART_TICKS;
use crate::monitor::{content_log_path, read_content_log_tail, DownloadMonitor, MAX_TAIL_BYTES};
use crate::profile::Platform;
use crate::progress::{
    apply_content_log_event, live_progress, parse_content_log_line, LiveProgressInput,
    UpdateTracker,
};
use crate::registry::{PollKind, Registry};
use crate::steam_process::list_steam_client_pids;
use crate::update::{format_file_size, is_update_running};
use gamelib_core::shutdown::Shutdown;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::time::{interval_at, Instant, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

/// The registry key the one watch registers under.
pub const CLIENT_UPDATES_POLL_KEY: &str = "client-updates";
/// The shutdown name held for the length of one check.
const REGISTRANT: &str = "steam-client-updates";
const CHANNEL: &str = "steamClientUpdates";

/// What the manifest of an installed game says about an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manifest {
    /// Fully installed, and Steam's update fields say running.
    Running,
    /// Fully installed, not running and nothing pending.
    Settled,
    /// Everything else, a missing or unreadable manifest too.
    Other,
}

pub fn manifest_state(fields: Option<&AcfUpdateFields>) -> Manifest {
    match fields {
        Some(f) if f.state_flags & STATE_FLAG_FULLY_INSTALLED == 0 => Manifest::Other,
        Some(f) if is_update_running(f) => Manifest::Running,
        Some(f) if !is_acf_update_pending(f) => Manifest::Settled,
        _ => Manifest::Other,
    }
}

/// What is known about the Steam client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steam {
    Running,
    NotRunning,
    /// The probe could not say. Never read as not running.
    Unknown,
}

/// What one check learned about one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// GameLib polls, installs, updates or removes the app.
    pub busy: bool,
    /// The library lists it as installed in Steam's own library.
    pub installed: bool,
    /// Steam's log says its update runs now.
    pub log_running: bool,
    pub manifest: Manifest,
    pub steam: Steam,
}

/// What a row remembers between checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Row {
    /// Checks in a row that could not learn whether Steam runs.
    pub unknown_checks: u32,
    /// Checks in a row on which the log or the manifest did not say "running".
    pub quiet_checks: u32,
}

/// Why a row ends without finishing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    TakenOver,
    NotInstalled,
    SteamGone,
    SteamUnknown,
    /// Paused, cancelled or queued.
    Stopped,
}

impl End {
    fn words(self) -> &'static str {
        match self {
            End::TakenOver => "GameLib has taken it over",
            End::NotInstalled => "not an installed Steam game",
            End::SteamGone => "Steam is not running",
            End::SteamUnknown => "Steam could not be probed",
            End::Stopped => "it stopped running",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// No row, and none starts.
    Nothing,
    Start,
    Keep(Row),
    Finish,
    End(End),
}

/// The next step for one app, first rule that fits. `row` is its row now, if it has one.
pub fn decide(row: Option<Row>, facts: &Facts) -> Decision {
    let running = facts.log_running && facts.manifest == Manifest::Running;
    let Some(row) = row else {
        return if !facts.busy && facts.installed && running && facts.steam == Steam::Running {
            Decision::Start
        } else {
            Decision::Nothing
        };
    };
    if facts.busy {
        return Decision::End(End::TakenOver);
    }
    if !facts.installed {
        return Decision::End(End::NotInstalled);
    }
    if facts.manifest == Manifest::Settled {
        return Decision::Finish;
    }
    if facts.steam == Steam::NotRunning {
        return Decision::End(End::SteamGone);
    }
    let unknown_checks = if facts.steam == Steam::Unknown {
        row.unknown_checks + 1
    } else {
        0
    };
    if unknown_checks >= CLIENT_UPDATES_UNKNOWN_TICKS {
        return Decision::End(End::SteamUnknown);
    }
    let quiet_checks = if running { 0 } else { row.quiet_checks + 1 };
    if quiet_checks > CLIENT_UPDATES_SETTLE_TICKS {
        return Decision::End(End::Stopped);
    }
    Decision::Keep(Row {
        unknown_checks,
        quiet_checks,
    })
}

/// Answers the Steam root, asked at every check.
pub type SteamRoot = Arc<dyn Fn() -> String + Send + Sync>;

/// A row and the figures it shows.
#[derive(Debug, Default)]
struct Tracked {
    row: Row,
    /// Checks since the row began, for the monitor restart cadence.
    ticks: u32,
    done: f64,
    /// 0 while unknown.
    total: f64,
    percent: f64,
}

impl Tracked {
    fn payload(&self, app_id: &str) -> Value {
        if self.total > 0.0 {
            let percent = self.percent.round().clamp(0.0, 99.0) as u64;
            json!({"appName": app_id, "percent": percent, "bytes": format_file_size(self.done)})
        } else {
            json!({"appName": app_id, "percent": 0})
        }
    }
}

/// What the checks remember.
#[derive(Default)]
struct Watched {
    root: Option<String>,
    log_offset: Option<u64>,
    /// The cut last line of the previous read.
    log_carry: String,
    /// The updates the log names as running.
    log: UpdateTracker,
    rows: BTreeMap<String, Tracked>,
    /// The last snapshot listed a row.
    listed: bool,
}

#[derive(Default)]
struct Control {
    started: bool,
    /// As `RunningPoll`: a task clears `started` only while its own generation is current.
    gen: u64,
    token: Option<CancellationToken>,
}

struct Inner {
    registry: Registry,
    sink: Arc<dyn StateSink>,
    /// This watch's own: a poll that stops its monitor must not stop this one.
    monitor: Arc<DownloadMonitor>,
    platform: Platform,
    root: SteamRoot,
    shutdown: Shutdown,
    control: Mutex<Control>,
    watched: tokio::sync::Mutex<Watched>,
}

/// The watcher, a boot-built instance. Cheap to clone.
#[derive(Clone)]
pub struct ClientUpdates {
    inner: Arc<Inner>,
}

/// Stops every monitor of the watch when the task ends: by a cancel, normally or by a panic.
struct StopMonitors(Arc<DownloadMonitor>);

impl Drop for StopMonitors {
    fn drop(&mut self) {
        self.0.stop_all();
    }
}

fn lock(m: &Mutex<Control>) -> MutexGuard<'_, Control> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn valid_app_id(app_id: &str) -> bool {
    (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// Feeds the lines appended to the log since the last read into the tracker.
fn read_log(watched: &mut Watched, path: &Path) {
    let (text, offset) = match read_content_log_tail(path, watched.log_offset) {
        Ok(read) => read,
        Err(e) => {
            // No log, no row. Another read error may pass, so what was read stays.
            if e.kind() == std::io::ErrorKind::NotFound {
                watched.log_offset = None;
                watched.log_carry.clear();
                watched.log.active.clear();
            }
            return;
        }
    };
    // The log got shorter: it is another file, and the cut line of the old one is not its start.
    if watched.log_offset.is_some_and(|old| offset < old) {
        watched.log_carry.clear();
    }
    watched.log_offset = Some(offset);
    let joined = std::mem::take(&mut watched.log_carry) + &text;
    let mut lines: Vec<&str> = joined.split('\n').collect();
    let carry = lines.pop().unwrap_or_default();
    if carry.len() as u64 <= MAX_TAIL_BYTES {
        watched.log_carry = carry.to_string();
    }
    for line in lines {
        if let Some(event) = parse_content_log_line(line) {
            apply_content_log_event(&mut watched.log, &event, 0.0);
        }
    }
}

impl ClientUpdates {
    pub fn new(
        registry: Registry,
        sink: Arc<dyn StateSink>,
        monitor: Arc<DownloadMonitor>,
        platform: Platform,
        root: SteamRoot,
        shutdown: Shutdown,
    ) -> Self {
        ClientUpdates {
            inner: Arc::new(Inner {
                registry,
                sink,
                monitor,
                platform,
                root,
                shutdown,
                control: Mutex::new(Control::default()),
                watched: tokio::sync::Mutex::new(Watched::default()),
            }),
        }
    }

    /// Start the watch. Idempotent. The first check comes one tick later.
    pub fn start(&self) {
        let (gen, token, guard) = {
            let mut control = lock(&self.inner.control);
            if control.started {
                return;
            }
            control.started = true;
            control.gen += 1;
            // Registered under the lock, as `RunningPoll::start`.
            let (token, guard) = self
                .inner
                .registry
                .register(PollKind::ClientUpdates, CLIENT_UPDATES_POLL_KEY);
            if let Some(old) = control.token.replace(token.clone()) {
                old.cancel();
            }
            (control.gen, token, guard)
        };
        let watch = self.clone();
        let shutdown = self.inner.shutdown.token();
        self.inner.registry.spawn(async move {
            let _guard = guard;
            // Declared after the guard, so it drops first: the monitors are stopped before the
            // registry counts the watch as ended.
            let _monitors = StopMonitors(watch.inner.monitor.clone());
            let period = Duration::from_millis(CLIENT_UPDATES_TICK_MS);
            let mut ticks = interval_at(Instant::now() + period, period);
            // A check that runs late delays the next.
            ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    biased;
                    _ = token.cancelled() => break,
                    _ = shutdown.cancelled() => break,
                    _ = ticks.tick() => {}
                }
                // The body needs its own race, or a cancel waits for the probe to answer.
                tokio::select! {
                    biased;
                    _ = token.cancelled() => break,
                    _ = shutdown.cancelled() => break,
                    _ = watch.check_once() => {}
                }
            }
            let mut control = lock(&watch.inner.control);
            if control.gen == gen {
                control.started = false;
            }
        });
    }

    /// Stop the monitor children. The exit path calls it for a check that overran its bound.
    pub fn stop_monitors(&self) {
        self.inner.monitor.stop_all();
    }

    /// One check. Holds a shutdown registrant for its length; does nothing once shutdown began.
    pub async fn check_once(&self) {
        if self.inner.shutdown.token().is_cancelled() {
            return;
        }
        let _registrant = self.inner.shutdown.register(REGISTRANT);
        let mut watched = self.inner.watched.lock().await;
        self.check(&mut watched).await;
    }

    async fn check(&self, watched: &mut Watched) {
        let root = (self.inner.root)();
        if watched.root.as_deref() != Some(root.as_str()) {
            // Another Steam folder: drop the rows quietly and read its log afresh.
            for app_id in watched.rows.keys() {
                self.inner.monitor.stop(app_id);
            }
            *watched = Watched {
                root: Some(root.clone()),
                listed: watched.listed,
                ..Watched::default()
            };
        }
        let roots = PollRoots {
            steam_root: root,
            bottle_steamapps_root: None,
            bridge_steamapps_root: None,
        };
        // An empty root would make the log path relative to the working directory.
        if !roots.steam_root.is_empty() {
            read_log(watched, &content_log_path(&roots));
        }

        let app_ids: BTreeSet<String> = watched
            .log
            .active
            .keys()
            .chain(watched.rows.keys())
            .filter(|id| valid_app_id(id))
            .cloned()
            .collect();
        let apps: Vec<(String, Facts, Option<AcfUpdateFields>)> = app_ids
            .into_iter()
            .map(|app_id| {
                let log_running = watched.log.active.contains_key(&app_id);
                let (facts, manifest) = self.observe(&app_id, &roots, log_running);
                (app_id, facts, manifest)
            })
            .collect();

        // The pid probe is a process: only for an app that passed every other fact, or a row.
        let wanted = apps.iter().any(|(app_id, facts, _)| {
            let if_running = Facts {
                steam: Steam::Running,
                ..*facts
            };
            watched.rows.contains_key(app_id) || decide(None, &if_running) == Decision::Start
        });
        let steam = if wanted {
            let pids = list_steam_client_pids(&**self.inner.registry.runner(), self.inner.platform);
            match pids.await {
                None => Steam::Unknown,
                Some(pids) if pids.is_empty() => {
                    // No update outlives Steam, so a log that ends mid-update is over.
                    watched.log.active.clear();
                    Steam::NotRunning
                }
                Some(_) => Steam::Running,
            }
        } else {
            Steam::Unknown
        };

        let mut finished = Vec::new();
        for (app_id, mut facts, manifest) in apps {
            // Asked again: GameLib may have taken the app over while the probe ran.
            facts.busy = facts.busy || self.busy(&app_id);
            facts.steam = steam;
            match decide(watched.rows.get(&app_id).map(|t| t.row), &facts) {
                Decision::Nothing => {}
                Decision::Start => {
                    let mut tracked = Tracked::default();
                    self.measure(&app_id, &mut tracked, manifest.as_ref(), &watched.log);
                    watched.rows.insert(app_id.clone(), tracked);
                    log::info!("steampoll: Steam's own update of appId {app_id} has a row");
                }
                Decision::Keep(row) => {
                    if let Some(tracked) = watched.rows.get_mut(&app_id) {
                        tracked.row = row;
                        self.measure(&app_id, tracked, manifest.as_ref(), &watched.log);
                    }
                }
                Decision::Finish => {
                    self.drop_row(watched, &app_id);
                    if self.apply_finished(&app_id, &roots).await {
                        log::info!("steampoll: Steam's own update of appId {app_id} finished");
                        finished.push(app_id);
                    } else {
                        log::info!(
                            "steampoll: the row of appId {app_id} ended: it does not read as installed"
                        );
                    }
                }
                Decision::End(end) => {
                    self.drop_row(watched, &app_id);
                    log::info!(
                        "steampoll: the row of appId {app_id} ended: {}",
                        end.words()
                    );
                }
            }
        }

        self.send(watched, finished);

        // After the snapshot, so that finding the pid does not delay a new row.
        for (app_id, tracked) in &mut watched.rows {
            if tracked.ticks % MONITOR_RESTART_TICKS == 0 && !self.inner.monitor.is_live(app_id) {
                self.inner.monitor.start(app_id, &roots).await;
            }
            tracked.ticks = tracked.ticks.wrapping_add(1);
        }
    }

    fn busy(&self, app_id: &str) -> bool {
        self.inner.registry.is_active(PollKind::Install, app_id)
            || self.inner.registry.is_active(PollKind::Uninstall, app_id)
            || self.inner.sink.native_in_flight(app_id)
    }

    /// The facts but for Steam, in the order of their cost: what is not needed is not read.
    fn observe(
        &self,
        app_id: &str,
        roots: &PollRoots,
        log_running: bool,
    ) -> (Facts, Option<AcfUpdateFields>) {
        let busy = self.busy(app_id);
        let installed = !busy && self.inner.sink.is_native_installed(app_id);
        let manifest = if installed {
            read_acf_update_state(roots, app_id, AcfSource::Native)
        } else {
            None
        };
        let facts = Facts {
            busy,
            installed,
            log_running,
            manifest: manifest_state(manifest.as_ref()),
            steam: Steam::Unknown,
        };
        (facts, manifest)
    }

    /// Brings the row's figures up to date: the monitor's reading where there is one, else the
    /// figures of the log's start line, both against the manifest's. With neither the row keeps
    /// what it had.
    fn measure(
        &self,
        app_id: &str,
        tracked: &mut Tracked,
        manifest: Option<&AcfUpdateFields>,
        log: &UpdateTracker,
    ) {
        let Some(fields) = manifest else {
            return;
        };
        let reading = match self.inner.platform {
            Platform::Darwin => self.inner.monitor.read(app_id),
            // The write counter's baseline is taken only while Steam runs the update.
            Platform::Win32 if is_update_running(fields) => self.inner.monitor.read_windows(
                app_id,
                fields.bytes_to_stage,
                fields.bytes_to_download,
            ),
            _ => None,
        };
        let (download_done, download_total) = reading
            .map(|r| (r.bytes_done, r.bytes_total))
            .or_else(|| {
                log.active
                    .get(app_id)
                    .map(|u| (u.download_done, u.download_total))
            })
            .unwrap_or((0.0, 0.0));
        let Some(live) = live_progress(&LiveProgressInput {
            download_done,
            download_total,
            cum_at_start: 0.0,
            cum_now: 0.0,
            acf_bytes_downloaded: fields.bytes_downloaded as f64,
            acf_bytes_to_download: fields.bytes_to_download as f64,
        }) else {
            return;
        };
        // The reused content counts too, as in Steam; else the share of the download.
        let percent = match reading {
            Some(r) => r.percent,
            None => log
                .active
                .get(app_id)
                .and_then(|u| u.percent(live.bytes_done)),
        }
        .unwrap_or(live.percent);
        // A row does not go back while it counts towards the same total.
        if live.total != tracked.total {
            (tracked.done, tracked.percent) = (0.0, 0.0);
        }
        tracked.done = tracked.done.max(live.bytes_done);
        tracked.percent = tracked.percent.max(percent);
        tracked.total = live.total;
    }

    fn drop_row(&self, watched: &mut Watched, app_id: &str) {
        watched.rows.remove(app_id);
        self.inner.monitor.stop(app_id);
    }

    /// Tells the owner a finished update's install facts, then that the update is done. False when
    /// the manifest does not read as installed: then nothing is applied.
    async fn apply_finished(&self, app_id: &str, roots: &PollRoots) -> bool {
        let AcfState::Installed {
            install_path,
            size_on_disk,
            buildid,
            ..
        } = read_acf_state(roots, app_id, AcfSource::Native)
        else {
            return false;
        };
        self.inner
            .sink
            .apply(StateEvent::Installed {
                app_id: app_id.to_string(),
                source: "native".to_string(),
                install_path,
                size_on_disk,
                buildid,
            })
            .await;
        self.inner
            .sink
            .apply(StateEvent::UpdateDone {
                app_id: app_id.to_string(),
                completed: true,
            })
            .await;
        true
    }

    fn send(&self, watched: &mut Watched, finished: Vec<String>) {
        if watched.rows.is_empty() && !watched.listed && finished.is_empty() {
            return;
        }
        watched.listed = !watched.rows.is_empty();
        let updates: Vec<Value> = watched
            .rows
            .iter()
            .map(|(app_id, tracked)| tracked.payload(app_id))
            .collect();
        self.inner.registry.host().emit_frontend(
            CHANNEL,
            vec![json!({"updates": updates, "finished": finished})],
        );
    }
}
