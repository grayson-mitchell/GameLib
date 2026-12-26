//! Phase 81 D-07 / D-10 / D-14: the adoption-watch task under paused time. The evidence rules
//! (Steam's ACF rewrite everywhere, a changed steam_osx pid on macOS only), the singleton task
//! lifecycle and the watch-arg validation.

use gamelib_steamfiles::readers::RegistryDword;
use gamelib_steampoll::adoption::{
    acf_rewritten_by_steam, validate_watch_args, AdoptionWatch, AdoptionWatchArgs,
    ADOPTION_POLL_KEY,
};
use gamelib_steampoll::constants::{
    ADOPTION_ACF_MAX_BYTES, ADOPTION_HELPER_SIGNED_IN_MIN_INTERVAL_MS, ADOPTION_HELPER_TIMEOUT_MS,
    ADOPTION_TICK_MS,
};
use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::{
    BoxFuture, Notification, PollHost, ProcessRunner, RunOutput, StreamingChild,
};
use gamelib_steampoll::profile::Platform;
use gamelib_steampoll::registry::{PollKind, Registry};
use gamelib_steampoll::testing::{
    FakeClock, RecordingHost, RecordingSink, ScriptedRunner, StreamRecord,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PGREP_MAC: &str = "/usr/bin/pgrep -x steam_osx";

/// A `PollHost` that forwards to a `RecordingHost` but names a bridge helper path, which the
/// recording host never does.
struct PathHost {
    inner: Arc<RecordingHost>,
    helper: Option<PathBuf>,
}

impl PollHost for PathHost {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        self.inner.emit_frontend(channel, args);
    }
    fn notify(&self, n: Notification) {
        self.inner.notify(n);
    }
    fn bridge_helper_path(&self) -> Option<PathBuf> {
        self.helper.clone()
    }
    fn shell_pid(&self) -> u32 {
        1
    }
}

struct Rig {
    watch: AdoptionWatch,
    host: Arc<RecordingHost>,
    runner: Arc<ScriptedRunner>,
    registry: Registry,
    clock: Arc<FakeClock>,
    /// The helper path the host reports (a real empty file), `None` for a rig with no helper.
    helper: Option<String>,
    _helper_dir: Option<tempfile::TempDir>,
    /// The Steam root the watch reads logs and VDFs from: always a scratch directory, never the
    /// real profile.
    steam_root: tempfile::TempDir,
}

async fn rig(platform: Platform) -> Rig {
    rig_inner(platform, false).await
}

/// A rig whose host names an existing helper file, so `--steam-appstate` calls reach the runner.
async fn rig_with_helper(platform: Platform) -> Rig {
    rig_inner(platform, true).await
}

async fn rig_inner(platform: Platform, with_helper: bool) -> Rig {
    let runner = Arc::new(ScriptedRunner::default());
    rig_with_runner(platform, with_helper, runner.clone(), runner).await
}

/// `runner` stays the rig's scripting handle; `registry_runner` is what the registry (and so the
/// watch's probes) actually runs through. They are the same object unless a test wraps it.
async fn rig_with_runner(
    platform: Platform,
    with_helper: bool,
    runner: Arc<ScriptedRunner>,
    registry_runner: Arc<dyn ProcessRunner>,
) -> Rig {
    let host = Arc::new(RecordingHost::new());
    let sink = Arc::new(RecordingSink::new(&host));
    let clock = Arc::new(FakeClock::new(1_000_000));
    let (helper_dir, helper_path) = if with_helper {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("steam-bridge-helper");
        std::fs::write(&path, "").unwrap();
        (Some(dir), Some(path))
    } else {
        (None, None)
    };
    let helper = helper_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    let path_host = Arc::new(PathHost {
        inner: host.clone(),
        helper: helper_path,
    });
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        path_host as Arc<dyn PollHost>,
        registry_runner,
        clock.clone(),
    );
    let steam_root = tempfile::tempdir().unwrap();
    // The rig's HKCU reader answers a missing `ActiveUser`, which is what `RealRegistry` answers on
    // Linux and macOS, so a Win32 rig never reads the operator's real Steam sign-in. A test that
    // needs a value swaps one in with `with_registry`.
    Rig {
        watch: AdoptionWatch::new(
            registry.clone(),
            sink,
            platform,
            Some(steam_root.path().to_path_buf()),
        )
        .with_registry_reader(FakeRegistry::new(Ok(None))),
        host,
        runner,
        registry,
        clock,
        helper,
        _helper_dir: helper_dir,
        steam_root,
    }
}

impl Rig {
    fn active(&self) -> bool {
        self.registry
            .is_active(PollKind::Adoption, ADOPTION_POLL_KEY)
    }

    /// The `adoptionState` events the sidecar was sent, as (appId, adopted, signedIn).
    fn events(&self) -> Vec<(String, bool, Option<bool>)> {
        self.host
            .records()
            .into_iter()
            .filter_map(|r| match r {
                StreamRecord::State(StateEvent::AdoptionState {
                    app_id,
                    adopted,
                    signed_in,
                    ..
                }) => Some((app_id, adopted, signed_in)),
                _ => None,
            })
            .collect()
    }

    /// The `adoptionState` events' `steam_running`, in order (the tick's own pid-list reading).
    fn events_steam_running(&self) -> Vec<Option<bool>> {
        self.host
            .records()
            .into_iter()
            .filter_map(|r| match r {
                StreamRecord::State(StateEvent::AdoptionState { steam_running, .. }) => {
                    Some(steam_running)
                }
                _ => None,
            })
            .collect()
    }

    fn script_pgrep(&self, outputs: Vec<RunOutput>) {
        self.runner.on(PGREP_MAC, outputs);
    }

    /// `<steamRoot>/logs/content_log.txt`.
    fn content_log(&self) -> PathBuf {
        self.steam_root.path().join("logs").join("content_log.txt")
    }

    /// Replaces the content_log with `lines`, creating `logs/` when needed.
    fn write_content_log(&self, content: &str) {
        let path = self.content_log();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    /// Appends to the content_log.
    fn append_content_log(&self, content: &str) {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(self.content_log())
            .unwrap();
        f.write_all(content.as_bytes()).unwrap();
    }

    /// Swaps the watch for one that reads HKCU through `reader`.
    fn with_registry(self, reader: Arc<dyn RegistryDword + Send + Sync>) -> Rig {
        Rig {
            watch: self.watch.with_registry_reader(reader),
            ..self
        }
    }

    /// Writes `<steamRoot>/steamapps/libraryfolders.vdf`.
    fn write_library_folders(&self, content: &str) {
        let dir = self.steam_root.path().join("steamapps");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("libraryfolders.vdf"), content).unwrap();
    }

    /// Writes `<steamRoot>/logs/connection_log.txt`.
    fn write_connection_log(&self, content: &str) {
        let dir = self.steam_root.path().join("logs");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("connection_log.txt"), content).unwrap();
    }

    /// What the Windows `tasklist` probe answers: the listed steam.exe pids, or none.
    fn script_tasklist(&self, pids: &[u32]) {
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let tasklist = format!(
            "{}\\System32\\tasklist.exe",
            system_root.trim_end_matches('\\')
        );
        let stdout = if pids.is_empty() {
            "INFO: No tasks are running which match the specified criteria.\r\n".to_string()
        } else {
            pids.iter()
                .map(|p| format!("\"steam.exe\",\"{p}\",\"Console\",\"1\",\"1 K\"\r\n"))
                .collect()
        };
        self.runner.on(
            &format!("{tasklist} /FI IMAGENAME eq steam.exe /FO CSV /NH"),
            vec![pgrep(Some(0), &stdout)],
        );
    }

    /// What the Linux `pgrep -x steam` probe answers: the listed pids, or none.
    fn script_linux_steam(&self, pids: &[u32]) {
        if pids.is_empty() {
            self.runner.on("pgrep -x steam", vec![pgrep(Some(1), "")]);
        } else {
            let out: String = pids.iter().map(|p| format!("{p}\n")).collect();
            self.runner.on("pgrep -x steam", vec![pgrep(Some(0), &out)]);
        }
    }

    fn helper_path(&self) -> &str {
        self.helper.as_deref().expect("rig built without a helper")
    }

    /// Scripts the `--steam-appstate` helper for `app_id`; lines are consumed in order, the last
    /// one repeats.
    fn script_helper(&self, app_id: &str, outputs: Vec<RunOutput>) {
        self.runner.on(
            &format!("{} --steam-appstate {app_id}", self.helper_path()),
            outputs,
        );
    }

    /// How many times the helper's `--steam-appstate` ran.
    fn helper_calls(&self) -> usize {
        self.runner
            .calls()
            .iter()
            .filter(|c| c.contains("--steam-appstate"))
            .count()
    }

    /// The `--steam-installapp` calls the watch made.
    fn install_app_calls(&self) -> Vec<String> {
        self.runner
            .calls()
            .into_iter()
            .filter(|c| c.contains("--steam-installapp"))
            .collect()
    }

    /// One adoption tick with the wall clock moving the same 5 s the paused timer does.
    async fn tick(&self) {
        self.clock.advance(ADOPTION_TICK_MS);
        tick().await;
    }
}

/// A helper answer line.
fn helper_ok(logged_on: u8, state: Option<u32>, installed: Option<u32>) -> RunOutput {
    let n = |v: Option<u32>| v.map_or("null".to_string(), |v| v.to_string());
    pgrep(
        Some(0),
        &format!(
            "{{\"result\":\"ok\",\"loggedOn\":{logged_on},\"state\":{},\"installed\":{}}}\n",
            n(state),
            n(installed)
        ),
    )
}

fn helper_unavailable(reason: &str) -> RunOutput {
    pgrep(
        Some(2),
        &format!("{{\"result\":\"unavailable\",\"reason\":\"{reason}\"}}\n"),
    )
}

/// Scripts the `--steam-installapp` call for app 480 with an ok answer and returns its key.
fn script_install_app_ok(r: &Rig, lib: &Library) -> String {
    let key = format!(
        "{} --steam-installapp 480 --library {}",
        r.helper_path(),
        lib.steamapps.parent().unwrap().to_string_lossy()
    );
    r.runner.on(
        &key,
        vec![pgrep(Some(0), "{\"result\":\"ok\",\"folderIndex\":0}\n")],
    );
    key
}

async fn settle() {
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

/// Advance exactly one adoption tick and let the task run. The first settle lets a freshly
/// spawned task create its interval before the clock moves.
async fn tick() {
    settle().await;
    tokio::time::advance(Duration::from_millis(ADOPTION_TICK_MS)).await;
    settle().await;
}

/// An ACF in the text format GameLib writes.
fn acf(app_id: &str, state_flags: &str, buildid: &str) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{app_id}\"\n\t\"Universe\"\t\t\"1\"\n\t\"name\"\t\t\"Synthetic Game\"\n\t\"StateFlags\"\t\t\"{state_flags}\"\n\t\"installdir\"\t\t\"SyntheticGame\"\n\t\"buildid\"\t\t\"{buildid}\"\n}}\n"
    )
}

/// What GameLib writes at handoff: StateFlags 1026, no real build yet.
fn handoff_acf(app_id: &str) -> String {
    acf(app_id, "1026", "0")
}

/// What Steam rewrites it to once it adopts the install.
fn adopted_acf(app_id: &str) -> String {
    acf(app_id, "4", "9044149")
}

struct Library {
    _dir: tempfile::TempDir,
    steamapps: PathBuf,
}

fn library() -> Library {
    let dir = tempfile::tempdir().unwrap();
    let steamapps = dir.path().join("SteamLibrary").join("steamapps");
    std::fs::create_dir_all(&steamapps).unwrap();
    Library {
        _dir: dir,
        steamapps,
    }
}

impl Library {
    fn manifest(&self, app_id: &str) -> PathBuf {
        self.steamapps.join(format!("appmanifest_{app_id}.acf"))
    }

    fn write(&self, app_id: &str, content: &str) {
        std::fs::write(self.manifest(app_id), content).unwrap();
    }

    fn args(&self, app_id: &str, steam_pid: u32) -> AdoptionWatchArgs {
        AdoptionWatchArgs {
            app_id: app_id.to_string(),
            manifest_path: self.manifest(app_id).to_string_lossy().into_owned(),
            baseline_content: handoff_acf(app_id),
            recorded_at_ms: 1_700_000_000_000.0,
            steam_pid,
            install_app_fallback: false,
        }
    }
}

fn pgrep(code: Option<i32>, stdout: &str) -> RunOutput {
    RunOutput {
        code,
        stdout: stdout.to_string(),
        stderr: String::new(),
    }
}

// ---- lifecycle ----

#[tokio::test(start_paused = true)]
async fn watch_registers_the_entry_and_starts_the_task() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    assert!(!r.active());
    r.watch.watch(lib.args("480", 0)).unwrap();
    assert!(r.active());
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
    // Nothing is emitted before the first tick.
    assert!(r.events().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_steam_rewritten_acf_reads_adopted_emits_once_and_the_task_exits() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &adopted_acf("480"));
    r.watch.watch(lib.args("480", 0)).unwrap();
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), true, None)]);
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active(), "the task exits when the last entry is adopted");
    // The event was applied once; a later tick applies nothing more.
    tick().await;
    assert_eq!(r.events().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_unchanged_manifest_emits_not_adopted_once_then_stays_quiet() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.watch.watch(lib.args("480", 0)).unwrap();
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    tick().await;
    tick().await;
    assert_eq!(r.events().len(), 1, "dedupe on (adopted, signedIn)");
    assert!(r.active(), "the entry is kept");
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
}

#[tokio::test(start_paused = true)]
async fn replacing_an_entry_resets_its_last_emitted_state() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.watch.watch(lib.args("480", 0)).unwrap();
    tick().await;
    assert_eq!(r.events().len(), 1);
    r.watch.watch(lib.args("480", 0)).unwrap();
    tick().await;
    assert_eq!(r.events().len(), 2);
    assert_eq!(r.watch.watched_app_ids().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_task_runs_until_the_last_entry_is_adopted() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &adopted_acf("480"));
    lib.write("481", &handoff_acf("481"));
    r.watch.watch(lib.args("480", 0)).unwrap();
    r.watch.watch(lib.args("481", 0)).unwrap();
    assert_eq!(
        r.watch.watched_app_ids(),
        vec!["480".to_string(), "481".to_string()]
    );
    tick().await;
    assert!(r.events().contains(&("480".to_string(), true, None)));
    assert_eq!(r.watch.watched_app_ids(), vec!["481".to_string()]);
    assert!(r.active(), "one entry is still pending");
    lib.write("481", &adopted_acf("481"));
    tick().await;
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active());
    // A later watch starts a fresh task.
    lib.write("482", &handoff_acf("482"));
    r.watch.watch(lib.args("482", 0)).unwrap();
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn unwatching_the_last_entry_stops_the_task_and_an_unknown_app_is_false() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.watch.watch(lib.args("480", 0)).unwrap();
    assert!(!r.watch.unwatch("999"));
    assert!(r.active());
    assert!(r.watch.unwatch("480"));
    settle().await;
    assert!(!r.active());
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.watch.unwatch("480"));
}

// ---- evidence ----

#[tokio::test(start_paused = true)]
async fn a_gamelib_written_flags_4_acf_with_identical_content_is_never_adopted() {
    // The mtime trap: TS and Rust timestamps are not bit-equal, so only content can tell Steam's
    // rewrite from GameLib's own StateFlags 4 file.
    let r = rig(Platform::Darwin).await;
    let lib = library();
    let same = adopted_acf("480");
    lib.write("480", &same);
    let mut args = lib.args("480", 0);
    args.baseline_content = same.clone();
    assert!(!acf_rewritten_by_steam(&same, &same));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    let reading = r.watch.read(&args).await;
    assert!(!reading.adopted);
    assert_eq!(reading.evidence, None);
}

#[tokio::test(start_paused = true)]
async fn a_placeholder_acf_is_not_adopted_even_when_its_content_differs() {
    let base = handoff_acf("480");
    assert!(!acf_rewritten_by_steam(&base, &acf("480", "2", "9044149")));
    assert!(!acf_rewritten_by_steam(&base, &acf("480", "18", "9044149")));
    assert!(!acf_rewritten_by_steam(&base, &acf("480", "4", "0")));
    assert!(!acf_rewritten_by_steam(&base, &acf("480", "4", "")));
    assert!(!acf_rewritten_by_steam(&base, "not an acf at all"));
    assert!(acf_rewritten_by_steam(&base, &adopted_acf("480")));
    // Bit 4 plus others still counts.
    assert!(acf_rewritten_by_steam(&base, &acf("480", "6", "1")));

    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &acf("480", "2", "9044149"));
    let reading = r.watch.read(&lib.args("480", 0)).await;
    assert!(!reading.adopted);
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_different_live_steam_reads_adopted_and_a_stopped_steam_does_not() {
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    let args = lib.args("480", 111);

    // Steam restarted: pgrep finds a different pid.
    r.script_pgrep(vec![pgrep(Some(0), "222\n")]);
    let reading = r.watch.read(&args).await;
    assert!(reading.adopted);
    assert_eq!(reading.evidence.as_deref(), Some("pid"));
    assert_eq!(reading.steam_running, Some(true));

    // Steam is not running at all (pgrep exit 1): a stopped Steam is no evidence on any OS
    // (G-90.4-2), so the record survives a quit.
    r.script_pgrep(vec![pgrep(Some(1), "")]);
    let reading = r.watch.read(&args).await;
    assert!(!reading.adopted);
    assert_eq!(reading.evidence, None);
    assert_eq!(reading.steam_running, Some(false));

    // The same pid is still live: nothing changed.
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    assert!(!r.watch.read(&args).await.adopted);

    // No recorded pid: a pid is no evidence.
    r.script_pgrep(vec![pgrep(Some(0), "222\n")]);
    assert!(!r.watch.read(&lib.args("480", 0)).await.adopted);
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_quit_steam_keeps_the_entry_until_a_different_steam_runs() {
    // G-90.4-2 decision 1: a normal Steam quit (pgrep exit 1, a definite empty list) must not
    // clear the pending record. Only a different live Steam reads as adopted.
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![
        pgrep(Some(0), "111\n"),
        pgrep(Some(1), ""),
        pgrep(Some(1), ""),
        pgrep(Some(1), ""),
        pgrep(Some(0), "222\n"),
    ]);
    r.watch.watch(lib.args("480", 111)).unwrap();
    tick().await;
    for _ in 0..3 {
        tick().await;
        assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
        assert!(r.active());
        assert!(r.events().iter().all(|(_, adopted, _)| !adopted));
    }
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), true, None)));
    assert!(!r.active());
}

#[tokio::test(start_paused = true)]
async fn the_adoption_event_says_whether_steam_runs_and_a_quit_alone_is_emitted() {
    // G-90.4-2: adopted and signedIn do not change on a quit with no helper (macOS) or with a
    // registry that is not read while Steam is stopped, so steamRunning is what is emitted.
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n"), pgrep(Some(1), "")]);
    r.watch.watch(lib.args("480", 111)).unwrap();
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    assert_eq!(r.events_steam_running(), vec![Some(true)]);
    tick().await;
    assert_eq!(r.events_steam_running(), vec![Some(true), Some(false)]);
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));

    let w = rig(Platform::Win32).await;
    let wlib = library();
    wlib.write("480", &handoff_acf("480"));
    w.script_tasklist(&[111]);
    w.watch.watch(wlib.args("480", 111)).unwrap();
    tick().await;
    assert_eq!(w.events_steam_running(), vec![Some(true)]);
    w.script_tasklist(&[]);
    tick().await;
    assert_eq!(w.events_steam_running(), vec![Some(true), Some(false)]);
    assert_eq!(w.events().last(), Some(&("480".to_string(), false, None)));
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_failing_pid_probe_is_not_adopted_and_keeps_the_entry() {
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    // pgrep exit 2 is an error, `None` is a timeout.
    r.script_pgrep(vec![pgrep(Some(2), "")]);
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert!(!reading.adopted);
    assert_eq!(reading.steam_running, None);
    r.script_pgrep(vec![pgrep(None, "")]);
    assert!(!r.watch.read(&lib.args("480", 111)).await.adopted);

    // Through the task: the entry survives ticks while the probe cannot answer.
    r.watch.watch(lib.args("480", 111)).unwrap();
    tick().await;
    tick().await;
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_macos_the_task_adopts_on_a_pid_change_and_exits() {
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n"), pgrep(Some(0), "222\n")]);
    r.watch.watch(lib.args("480", 111)).unwrap();
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    tick().await;
    assert_eq!(
        r.events(),
        vec![
            ("480".to_string(), false, None),
            ("480".to_string(), true, None)
        ]
    );
    assert!(!r.active());
}

#[tokio::test(start_paused = true)]
async fn on_windows_and_linux_a_pid_change_alone_is_never_adopted() {
    // Spikes 087 and 088 (r4): a sign-out restarts Steam without adopting anything.
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.runner.on("pgrep -x steam", vec![pgrep(Some(0), "222\n")]);
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert!(!reading.adopted);
    assert_eq!(reading.steam_running, Some(true));

    let w = rig(Platform::Win32).await;
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let tasklist = format!(
        "{}\\System32\\tasklist.exe",
        system_root.trim_end_matches('\\')
    );
    w.runner.on(
        &format!("{tasklist} /FI IMAGENAME eq steam.exe /FO CSV /NH"),
        vec![pgrep(
            Some(0),
            "\"steam.exe\",\"222\",\"Console\",\"1\",\"1 K\"\r\n",
        )],
    );
    let reading = w.watch.read(&lib.args("480", 111)).await;
    assert!(!reading.adopted);
    assert_eq!(reading.steam_running, Some(true));

    // Through the task on Linux: ticks never read it as adopted either.
    r.watch.watch(lib.args("480", 111)).unwrap();
    tick().await;
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn a_missing_or_unreadable_manifest_never_adopts_and_never_drops_the_entry() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    // No file written at all.
    r.watch.watch(lib.args("480", 0)).unwrap();
    tick().await;
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
    assert!(r.active());

    // A directory where the manifest should be is unreadable, not an error.
    std::fs::create_dir(lib.manifest("481")).unwrap();
    let reading = r.watch.read(&lib.args("481", 0)).await;
    assert!(!reading.adopted);

    // The manifest appears rewritten: the next tick adopts.
    lib.write("480", &adopted_acf("480"));
    tick().await;
    assert!(r.events().contains(&("480".to_string(), true, None)));
}

#[tokio::test(start_paused = true)]
async fn an_oversized_manifest_is_no_evidence() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    let huge = format!(
        "{}\n{}",
        adopted_acf("480"),
        "#".repeat(ADOPTION_ACF_MAX_BYTES as usize + 1)
    );
    lib.write("480", &huge);
    assert!(!r.watch.read(&lib.args("480", 0)).await.adopted);
}

#[tokio::test(start_paused = true)]
async fn read_evaluates_without_registering_an_entry_or_starting_the_task() {
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &adopted_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert!(reading.adopted);
    assert_eq!(reading.evidence.as_deref(), Some("acf"));
    assert_eq!(reading.steam_running, Some(true));
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active());
    assert!(r.events().is_empty());
}

// ---- validation ----

#[tokio::test(start_paused = true)]
async fn validate_rejects_bad_watch_args_and_watch_refuses_them() {
    let lib = library();
    let good = lib.args("480", 0);
    assert!(validate_watch_args(&good).is_ok());

    let mut a = good.clone();
    a.app_id = "48x".into();
    assert!(validate_watch_args(&a).is_err());
    a.app_id = "12345678901".into();
    assert!(validate_watch_args(&a).is_err(), "11 digits");
    a.app_id = String::new();
    assert!(validate_watch_args(&a).is_err());

    let mut a = good.clone();
    a.manifest_path = "steamapps/appmanifest_480.acf".into();
    assert!(validate_watch_args(&a).is_err(), "relative path");

    let mut a = good.clone();
    a.manifest_path = lib
        .steamapps
        .join("appmanifest_481.acf")
        .to_string_lossy()
        .into_owned();
    assert!(
        validate_watch_args(&a).is_err(),
        "file name for another app"
    );

    let mut a = good.clone();
    a.manifest_path = lib
        .steamapps
        .join("notes.acf")
        .to_string_lossy()
        .into_owned();
    assert!(validate_watch_args(&a).is_err());

    let mut a = good.clone();
    let elsewhere: &Path = lib.steamapps.parent().unwrap();
    a.manifest_path = elsewhere
        .join("appmanifest_480.acf")
        .to_string_lossy()
        .into_owned();
    assert!(validate_watch_args(&a).is_err(), "parent is not steamapps");

    // The parent directory name is case-insensitive.
    let upper = lib.steamapps.parent().unwrap().join("SteamApps");
    let mut a = good.clone();
    a.manifest_path = upper
        .join("appmanifest_480.acf")
        .to_string_lossy()
        .into_owned();
    assert!(validate_watch_args(&a).is_ok());

    let mut a = good.clone();
    a.baseline_content = "x".repeat(ADOPTION_ACF_MAX_BYTES as usize + 1);
    assert!(validate_watch_args(&a).is_err());

    let mut a = good.clone();
    a.recorded_at_ms = f64::NAN;
    assert!(validate_watch_args(&a).is_err());
    a.recorded_at_ms = f64::INFINITY;
    assert!(validate_watch_args(&a).is_err());

    // watch refuses, registers nothing, starts nothing.
    let r = rig(Platform::Linux).await;
    let mut bad = good;
    bad.app_id = "nope".into();
    assert!(r.watch.watch(bad).is_err());
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active());
}

#[test]
fn watch_args_deserialize_camel_case_and_reject_unknown_keys() {
    let ok: AdoptionWatchArgs = serde_json::from_str(
        r#"{"appId":"480","manifestPath":"/x/steamapps/appmanifest_480.acf","baselineContent":"b","recordedAtMs":1.5,"steamPid":7}"#,
    )
    .unwrap();
    assert_eq!(ok.steam_pid, 7);
    assert!(!ok.install_app_fallback);
    assert!(serde_json::from_str::<AdoptionWatchArgs>(
        r#"{"appId":"480","manifestPath":"/x","baselineContent":"b","recordedAtMs":1,"steamPid":7,"extra":1}"#
    )
    .is_err());
}

// ---- macOS helper reading (81-04, D-07 / D-08 / D-09 / D-10) ----

#[tokio::test(start_paused = true)]
async fn on_macos_helper_state_with_bit_4_reads_adopted_without_an_acf_or_pid_change() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper("480", vec![helper_ok(1, Some(4), Some(15))]);

    // read(): unchanged ACF, same pid, helper says 4.
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert!(reading.adopted);
    assert_eq!(reading.evidence.as_deref(), Some("helper"));
    assert_eq!(reading.helper_state, Some(4));
    assert_eq!(reading.signed_in, Some(true));

    // Through the task: adopted on the first tick, event carries signedIn, the entry goes.
    r.watch.watch(lib.args("480", 111)).unwrap();
    r.tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), true, Some(true))]);
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active());
    // Bit 4 plus other bits still counts.
    r.script_helper("480", vec![helper_ok(1, Some(6), None)]);
    assert!(r.watch.read(&lib.args("480", 111)).await.adopted);
}

#[tokio::test(start_paused = true)]
async fn on_macos_signing_in_adopts_by_itself_and_never_calls_install_app() {
    // The 112100 regression: Steam open at the sign-in screen, the operator signs in, same pid.
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![
            helper_ok(0, Some(1), Some(0)),
            helper_ok(0, Some(1026), Some(15)),
            helper_ok(1, Some(4), Some(15)),
        ],
    );
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    r.watch.watch(args).unwrap();

    r.tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, Some(false))]);
    r.tick().await;
    assert_eq!(r.events().len(), 1, "still (false, signed out): deduped");
    r.tick().await;
    assert_eq!(
        r.events(),
        vec![
            ("480".to_string(), false, Some(false)),
            ("480".to_string(), true, Some(true))
        ]
    );
    assert!(!r.active());
    assert!(
        r.install_app_calls().is_empty(),
        "sign-in adopts by itself: {:?}",
        r.install_app_calls()
    );
}

#[tokio::test(start_paused = true)]
async fn on_macos_install_app_fires_once_after_a_seen_sign_in_that_does_not_adopt() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    // Signed out, then signed in and stuck at 1026.
    r.script_helper(
        "480",
        vec![
            helper_ok(0, Some(1), Some(0)),
            helper_ok(1, Some(1026), Some(15)),
        ],
    );
    let key = script_install_app_ok(&r, &lib);
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    r.watch.watch(args).unwrap();

    r.tick().await; // signed out
    assert!(r.install_app_calls().is_empty());
    r.tick().await; // signed in, the window opens
    assert!(r.install_app_calls().is_empty());
    // Not yet: less than the delay has passed since the sign-in reading.
    r.tick().await; // +5 s
    assert!(r.install_app_calls().is_empty());
    r.tick().await; // +10 s: still not 4, fire
    assert_eq!(r.install_app_calls(), vec![key.clone()]);
    // Never again, however long it stays stuck.
    for _ in 0..6 {
        r.tick().await;
    }
    assert_eq!(r.install_app_calls(), vec![key]);
    assert!(r.active(), "the entry is kept");
}

// G-90.4-5 / WR-02: a Steam quit inside the D-09 delay drops the window and never spends the shot.
#[tokio::test(start_paused = true)]
async fn on_macos_install_app_never_fires_for_a_stopped_steam_and_fires_once_after_a_restart() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![
            helper_ok(0, Some(1), Some(0)),
            helper_ok(1, Some(1026), Some(15)),
        ],
    );
    let key = script_install_app_ok(&r, &lib);
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    r.watch.watch(args).unwrap();

    r.tick().await; // signed out
    r.tick().await; // signed in, the window opens
    assert!(r.install_app_calls().is_empty());
    assert_eq!(r.helper_calls(), 2);

    // Steam quits inside the delay and stays stopped well past it.
    r.script_pgrep(vec![pgrep(Some(1), "")]);
    for _ in 0..4 {
        r.tick().await;
        assert!(
            r.install_app_calls().is_empty(),
            "no InstallApp for a stopped Steam"
        );
        assert_eq!(r.helper_calls(), 2, "no helper run for a stopped Steam");
        assert!(r.active(), "the entry stays watched");
    }

    // Steam restarts and signs in without adopting: a new window opens on this tick.
    r.script_pgrep(vec![pgrep(Some(0), "222\n")]);
    r.script_helper("480", vec![helper_ok(1, Some(1026), Some(15))]);
    r.tick().await; // restart sign-in reading
    assert!(r.install_app_calls().is_empty());
    r.tick().await; // +5 s
    assert!(r.install_app_calls().is_empty());
    r.tick().await; // +10 s: fire
    assert_eq!(r.install_app_calls(), vec![key.clone()]);
    for _ in 0..6 {
        r.tick().await;
    }
    assert_eq!(r.install_app_calls(), vec![key], "exactly once");
    assert!(r.active(), "the entry is kept");
}

// G-90.4-5 / WR-02: the fallback waits for a definite live Steam, and a helper failure keeps the window.
#[tokio::test(start_paused = true)]
async fn on_macos_install_app_waits_for_a_definite_live_steam() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![
            helper_ok(0, Some(1), Some(0)),
            helper_ok(1, Some(1026), Some(15)),
        ],
    );
    let key = script_install_app_ok(&r, &lib);
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    r.watch.watch(args).unwrap();

    r.tick().await; // signed out
    r.tick().await; // signed in, the window opens
    assert!(r.install_app_calls().is_empty());

    // The pid probe errors (steam_running None) and the helper cannot answer, past the delay.
    r.script_pgrep(vec![pgrep(Some(2), "")]);
    r.script_helper(
        "480",
        vec![helper_unavailable("method-unverified:BLoggedOn")],
    );
    for _ in 0..4 {
        r.tick().await;
        assert!(
            r.install_app_calls().is_empty(),
            "an inconclusive probe never fires the fallback"
        );
        assert!(r.active(), "the entry stays watched");
    }

    // A definite live Steam returns: the window stayed open, so it fires on this tick.
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper("480", vec![helper_ok(1, Some(1026), Some(15))]);
    r.tick().await;
    assert_eq!(r.install_app_calls(), vec![key.clone()]);
    for _ in 0..4 {
        r.tick().await;
    }
    assert_eq!(r.install_app_calls(), vec![key], "exactly once");
}

#[tokio::test(start_paused = true)]
async fn on_macos_install_app_does_not_fire_when_adopted_before_the_delay() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![
            helper_ok(0, Some(1), None),
            helper_ok(1, Some(1026), None),
            helper_ok(1, Some(4), None),
        ],
    );
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    r.watch.watch(args).unwrap();
    for _ in 0..5 {
        r.tick().await;
    }
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), true, Some(true)))
    );
    assert!(r.install_app_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn on_macos_install_app_never_fires_without_the_setting_or_without_a_seen_sign_out() {
    // Setting off: signed out, then signed in and stuck, never called.
    let off = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    off.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    off.script_helper(
        "480",
        vec![helper_ok(0, Some(1), None), helper_ok(1, Some(1026), None)],
    );
    off.watch.watch(lib.args("480", 111)).unwrap();
    for _ in 0..8 {
        off.tick().await;
    }
    assert!(off.install_app_calls().is_empty());

    // Setting on, but signed in from the first reading: no signed-out reading was ever seen.
    let on = rig_with_helper(Platform::Darwin).await;
    on.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    on.script_helper("480", vec![helper_ok(1, Some(1026), None)]);
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    on.watch.watch(args).unwrap();
    for _ in 0..8 {
        on.tick().await;
    }
    assert!(on.install_app_calls().is_empty());
    assert_eq!(on.events(), vec![("480".to_string(), false, Some(true))]);
}

#[tokio::test(start_paused = true)]
async fn on_macos_the_helper_refutes_a_pid_change_when_its_state_is_not_4() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    // The recorded pid 111 is gone: Steam restarted as 222.
    r.script_pgrep(vec![pgrep(Some(0), "222\n")]);
    r.script_helper("480", vec![helper_ok(1, Some(1), Some(3))]);
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert!(!reading.adopted, "state 1: restarted but not adopted");
    assert_eq!(reading.helper_state, Some(1));
    assert_eq!(reading.evidence, None);

    // Through the task as well.
    r.watch.watch(lib.args("480", 111)).unwrap();
    r.tick().await;
    r.tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, Some(true))]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_helper_with_no_answer_leaves_the_pid_rule_standing() {
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    let cases = [
        helper_unavailable("steam-not-running"),
        helper_unavailable("unsupported-arch"),
        pgrep(None, ""),
        pgrep(Some(0), "not json\n"),
        // Signed out answers with no state: nothing definite to refute with.
        helper_ok(0, None, None),
    ];
    for helper in cases {
        let r = rig_with_helper(Platform::Darwin).await;
        r.script_pgrep(vec![pgrep(Some(0), "222\n")]);
        r.script_helper("480", vec![helper.clone()]);
        let reading = r.watch.read(&lib.args("480", 111)).await;
        assert!(reading.adopted, "{helper:?}");
        assert_eq!(reading.evidence.as_deref(), Some("pid"), "{helper:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn on_macos_an_unavailable_helper_never_adopts_reports_unknown_and_keeps_the_entry() {
    // D-10: a missing helper (no path), then one that fails every tick.
    let missing = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    missing.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    missing.watch.watch(lib.args("480", 111)).unwrap();
    missing.tick().await;
    missing.tick().await;
    assert_eq!(missing.events(), vec![("480".to_string(), false, None)]);
    assert!(missing.active());

    let r = rig_with_helper(Platform::Darwin).await;
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![helper_unavailable("method-unverified:BLoggedOn")],
    );
    r.watch.watch(lib.args("480", 111)).unwrap();
    for _ in 0..4 {
        r.tick().await;
    }
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
    assert!(r.active());
    assert_eq!(r.helper_calls(), 4, "unknown is probed every tick");
}

#[tokio::test(start_paused = true)]
async fn on_macos_the_helper_is_rate_limited_while_signed_in_and_unchanged() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper("480", vec![helper_ok(1, Some(1026), Some(3))]);
    r.watch.watch(lib.args("480", 0)).unwrap();

    let ticks_per_interval = ADOPTION_HELPER_SIGNED_IN_MIN_INTERVAL_MS / ADOPTION_TICK_MS;
    r.tick().await;
    assert_eq!(r.helper_calls(), 1, "the first tick asks");
    for _ in 1..ticks_per_interval {
        r.tick().await;
    }
    assert_eq!(r.helper_calls(), 1, "signed in and unchanged: reused");
    r.tick().await;
    assert_eq!(r.helper_calls(), 2, "one interval later: asked again");
    assert_eq!(r.events(), vec![("480".to_string(), false, Some(true))]);
}

#[tokio::test(start_paused = true)]
async fn on_macos_signed_out_is_probed_every_tick_and_a_pid_list_change_re_probes() {
    let signed_out = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    signed_out.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    signed_out.script_helper("480", vec![helper_ok(0, Some(1), None)]);
    signed_out.watch.watch(lib.args("480", 0)).unwrap();
    for _ in 0..3 {
        signed_out.tick().await;
    }
    assert_eq!(signed_out.helper_calls(), 3);

    let r = rig_with_helper(Platform::Darwin).await;
    // Ticks 1 and 2 see pid 111, tick 3 sees a restart (222), tick 4 stays on 222.
    r.script_pgrep(vec![
        pgrep(Some(0), "111\n"),
        pgrep(Some(0), "111\n"),
        pgrep(Some(0), "222\n"),
        pgrep(Some(0), "222\n"),
    ]);
    r.script_helper("480", vec![helper_ok(1, Some(1026), None)]);
    r.watch.watch(lib.args("480", 0)).unwrap();
    r.tick().await;
    r.tick().await;
    assert_eq!(r.helper_calls(), 1);
    r.tick().await;
    assert_eq!(r.helper_calls(), 2, "the pid list changed on this tick");
    r.tick().await;
    assert_eq!(r.helper_calls(), 2);
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_stopped_steam_never_spawns_the_helper() {
    // G-90.4-2: the watch outlives a Steam quit, so it must not spawn the helper every tick for
    // a Steam the pid list says is not running.
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(1), "")]);
    r.script_helper("480", vec![helper_ok(1, Some(1026), None)]);
    r.watch.watch(lib.args("480", 0)).unwrap();
    for _ in 0..3 {
        r.tick().await;
    }
    assert_eq!(r.helper_calls(), 0);
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    let reading = r.watch.read(&lib.args("480", 0)).await;
    assert_eq!(r.helper_calls(), 0);
    assert_eq!(reading.signed_in, None);
    assert_eq!(reading.helper_state, None);
    assert_eq!(reading.steam_running, Some(false));
    // Steam runs again: the pid list changed, so the next tick asks.
    r.script_pgrep(vec![pgrep(Some(0), "222\n")]);
    r.tick().await;
    assert_eq!(r.helper_calls(), 1);
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
}

/// After the first tick, ticks a signed-in, unchanged Steam until the helper is asked a second
/// time (the rate limit lets one interval pass).
async fn tick_to_the_second_helper_probe(r: &Rig) {
    let ticks_per_interval = ADOPTION_HELPER_SIGNED_IN_MIN_INTERVAL_MS / ADOPTION_TICK_MS;
    for _ in 1..ticks_per_interval {
        r.tick().await;
    }
    assert_eq!(r.helper_calls(), 1, "still reused");
    r.tick().await;
    assert_eq!(r.helper_calls(), 2, "the second probe landed on this tick");
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_steam_that_logs_off_and_exits_never_reads_signed_out() {
    // G-90.4-2 decision 2: between Steam's LogOff and the steam_osx exit the helper reads
    // BLoggedOn=0. That reading is held one tick; the next tick sees Steam stopped.
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![
            helper_ok(1, Some(1026), None),
            helper_ok(0, Some(1026), None),
        ],
    );
    r.watch.watch(lib.args("480", 111)).unwrap();
    r.tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, Some(true))]);
    tick_to_the_second_helper_probe(&r).await;
    // The helper said signed out on that tick, and nothing new was emitted.
    assert_eq!(r.events(), vec![("480".to_string(), false, Some(true))]);
    // Steam exits within the tick.
    r.script_pgrep(vec![pgrep(Some(1), "")]);
    r.tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    assert!(r.events().iter().all(|(_, _, s)| *s != Some(false)));
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_real_sign_out_is_emitted_one_tick_later() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper(
        "480",
        vec![
            helper_ok(1, Some(1026), None),
            helper_ok(0, Some(1026), None),
        ],
    );
    r.watch.watch(lib.args("480", 111)).unwrap();
    r.tick().await;
    tick_to_the_second_helper_probe(&r).await;
    assert_eq!(r.events(), vec![("480".to_string(), false, Some(true))]);
    // Still running and still signed out on the next tick: now it is emitted.
    r.tick().await;
    assert_eq!(
        r.events(),
        vec![
            ("480".to_string(), false, Some(true)),
            ("480".to_string(), false, Some(false))
        ]
    );
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);

    // A held flip that reads signed in again on the next tick emits nothing: the blip is never
    // shown.
    let b = rig_with_helper(Platform::Darwin).await;
    b.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    b.script_helper(
        "480",
        vec![
            helper_ok(1, Some(1026), None),
            helper_ok(0, Some(1026), None),
            helper_ok(1, Some(1026), None),
        ],
    );
    b.watch.watch(lib.args("480", 111)).unwrap();
    b.tick().await;
    tick_to_the_second_helper_probe(&b).await;
    b.tick().await;
    b.tick().await;
    assert_eq!(b.events(), vec![("480".to_string(), false, Some(true))]);
}

#[tokio::test(start_paused = true)]
async fn on_macos_read_always_asks_the_helper_once_and_returns_its_answer() {
    let r = rig_with_helper(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.script_helper("480", vec![helper_ok(1, Some(1026), Some(9))]);
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert_eq!(r.helper_calls(), 1);
    assert!(!reading.adopted);
    assert_eq!(reading.helper_state, Some(1026));
    assert_eq!(reading.signed_in, Some(true));
    // A second read asks again (no entry, no cache) and never fires InstallApp.
    let mut args = lib.args("480", 111);
    args.install_app_fallback = true;
    r.script_helper("480", vec![helper_ok(0, Some(1), None)]);
    let reading = r.watch.read(&args).await;
    assert_eq!(r.helper_calls(), 2);
    assert_eq!(reading.signed_in, Some(false));
    assert_eq!(reading.helper_state, Some(1));
    assert!(r.install_app_calls().is_empty());
    assert!(r.watch.watched_app_ids().is_empty());
}

#[tokio::test(start_paused = true)]
async fn windows_and_linux_never_spawn_the_helper() {
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    for platform in [Platform::Linux, Platform::Win32] {
        let r = rig_with_helper(platform).await;
        r.script_helper("480", vec![helper_ok(1, Some(4), Some(1))]);
        let mut args = lib.args("480", 111);
        args.install_app_fallback = true;
        let reading = r.watch.read(&args).await;
        assert!(!reading.adopted, "{platform:?}: helper state is not read");
        assert_eq!(reading.signed_in, None);
        assert_eq!(reading.helper_state, None);
        r.watch.watch(args).unwrap();
        for _ in 0..4 {
            r.tick().await;
        }
        assert_eq!(r.helper_calls(), 0, "{platform:?}");
        assert!(r.install_app_calls().is_empty(), "{platform:?}");
        assert!(
            r.runner
                .calls()
                .iter()
                .all(|c| !c.contains("steam-bridge-helper")),
            "{platform:?}"
        );
    }
}

// ---- content_log rescan evidence (81-05 task 1) ----

/// The line Steam logs when it rescans `lib`'s steamapps folder and finds `count` apps, in the
/// mixed-separator shape macOS writes (`<dir>\appmanifest_*.acf`) with CRLF endings.
fn loaded_line(lib: &Library, count: u32) -> String {
    format!(
        "[2026-11-18 10:00:00] Loaded {count} apps from install folder \"{}\\appmanifest_*.acf\".\r\n",
        lib.steamapps.display()
    )
}

async fn adopts_on_a_content_log_rescan(platform: Platform) {
    let r = rig(platform).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.write_content_log(&loaded_line(&lib, 3));
    let args = lib.args("480", 111);
    r.watch.watch(args.clone()).unwrap();

    // A rescan that finds the same count is not evidence.
    r.append_content_log(&loaded_line(&lib, 3));
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);

    // A rescan that finds one more app is. `read` sees it without advancing the watch.
    r.append_content_log(&loaded_line(&lib, 4));
    let reading = r.watch.read(&args).await;
    assert!(reading.adopted, "{platform:?}");
    assert_eq!(reading.evidence.as_deref(), Some("log"));
    assert!(r.watch.watched_app_ids().contains(&"480".to_string()));

    tick().await;
    assert_eq!(
        r.events(),
        vec![
            ("480".to_string(), false, None),
            ("480".to_string(), true, None)
        ]
    );
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active());
}

#[tokio::test(start_paused = true)]
async fn on_linux_a_content_log_rescan_with_one_more_app_adopts() {
    adopts_on_a_content_log_rescan(Platform::Linux).await;
}

#[tokio::test(start_paused = true)]
async fn on_windows_a_content_log_rescan_with_one_more_app_adopts() {
    adopts_on_a_content_log_rescan(Platform::Win32).await;
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_content_log_rescan_backs_up_the_other_evidence() {
    let r = rig(Platform::Darwin).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.write_content_log(&loaded_line(&lib, 3));
    // Steam stays up with the recorded pid and there is no helper, so only the log can speak.
    r.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    r.watch.watch(lib.args("480", 111)).unwrap();
    r.append_content_log(&loaded_line(&lib, 4));
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), true, None)));
}

#[tokio::test(start_paused = true)]
async fn a_missing_content_log_is_no_evidence_and_never_panics() {
    for platform in [Platform::Linux, Platform::Win32] {
        let r = rig(platform).await;
        let lib = library();
        lib.write("480", &handoff_acf("480"));
        // No logs/ directory at all, before and after the watch starts.
        r.watch.watch(lib.args("480", 111)).unwrap();
        tick().await;
        tick().await;
        assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
        assert!(r.active(), "{platform:?}");
        // A log that only appears later has no prior count for the folder: the rule stays off.
        r.write_content_log(&loaded_line(&lib, 9));
        tick().await;
        assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
        // An unreadable log (a directory where the file should be) is no evidence either.
        std::fs::remove_file(r.content_log()).unwrap();
        std::fs::create_dir(r.content_log()).unwrap();
        tick().await;
        assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    }
}

#[tokio::test(start_paused = true)]
async fn read_skips_the_log_evidence_for_an_app_that_is_not_watched() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.write_content_log(&loaded_line(&lib, 3));
    r.append_content_log(&loaded_line(&lib, 9));
    let reading = r.watch.read(&lib.args("480", 111)).await;
    assert!(!reading.adopted);
}

// ---- Linux libraryfolders evidence and the Windows/Linux readings (81-05 task 2) ----

const VDF_LISTING_480: &str = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/home/u/.steam/steam\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"228980\"\t\t\"1\"\n\t\t\t\"480\"\t\t\"2\"\n\t\t}\n\t}\n}\n";

/// A registry that answers one scripted `ActiveUser` value and remembers the subkeys it was asked.
struct FakeRegistry {
    answer: Mutex<Result<Option<u32>, ()>>,
    reads: Mutex<Vec<(String, String)>>,
}

impl FakeRegistry {
    fn new(answer: Result<Option<u32>, ()>) -> Arc<Self> {
        Arc::new(FakeRegistry {
            answer: Mutex::new(answer),
            reads: Mutex::new(Vec::new()),
        })
    }
    fn set(&self, answer: Result<Option<u32>, ()>) {
        *self.answer.lock().unwrap() = answer;
    }
}

impl RegistryDword for FakeRegistry {
    fn hkcu_dword(&self, subkey: &str, value: &str) -> Result<Option<u32>, ()> {
        self.reads
            .lock()
            .unwrap()
            .push((subkey.to_string(), value.to_string()));
        *self.answer.lock().unwrap()
    }
}

#[tokio::test(start_paused = true)]
async fn on_linux_a_libraryfolders_listing_newer_than_the_record_adopts() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.write_library_folders(VDF_LISTING_480);
    let args = lib.args("480", 111);
    let reading = r.watch.read(&args).await;
    assert!(reading.adopted);
    assert_eq!(reading.evidence.as_deref(), Some("libraryfolders"));

    r.watch.watch(args).unwrap();
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), true, None)]);
    assert!(r.watch.watched_app_ids().is_empty());
}

#[tokio::test(start_paused = true)]
async fn on_linux_a_libraryfolders_listing_older_than_the_record_is_not_adopted() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.write_library_folders(VDF_LISTING_480);
    let mut args = lib.args("480", 111);
    // Recorded a long time after the file was written.
    args.recorded_at_ms = 4_100_000_000_000.0;
    assert!(!r.watch.read(&args).await.adopted);
    r.watch.watch(args).unwrap();
    tick().await;
    tick().await;
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_linux_an_app_missing_from_libraryfolders_is_not_adopted() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.write_library_folders(&VDF_LISTING_480.replace("\"480\"", "\"481\""));
    assert!(!r.watch.read(&lib.args("480", 111)).await.adopted);
}

#[tokio::test(start_paused = true)]
async fn on_linux_a_changed_steam_pid_is_never_adopted() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_linux_steam(&[222]);
    let args = lib.args("480", 111);
    r.watch.watch(args.clone()).unwrap();
    for _ in 0..3 {
        tick().await;
    }
    assert!(!r.watch.read(&args).await.adopted);
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_linux_a_stopped_steam_with_a_recorded_pid_is_never_adopted() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_linux_steam(&[]);
    let args = lib.args("480", 111);
    let reading = r.watch.read(&args).await;
    assert!(!reading.adopted);
    assert_eq!(reading.steam_running, Some(false));
    r.watch.watch(args).unwrap();
    for _ in 0..3 {
        tick().await;
    }
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_windows_a_changed_steam_pid_is_never_adopted() {
    let r = rig(Platform::Win32).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_tasklist(&[222]);
    let args = lib.args("480", 111);
    r.watch.watch(args.clone()).unwrap();
    for _ in 0..3 {
        tick().await;
    }
    assert!(!r.watch.read(&args).await.adopted);
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_windows_a_stopped_steam_with_a_recorded_pid_is_never_adopted() {
    let r = rig(Platform::Win32).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_tasklist(&[]);
    let args = lib.args("480", 111);
    let reading = r.watch.read(&args).await;
    assert!(!reading.adopted);
    assert_eq!(reading.steam_running, Some(false));
    r.watch.watch(args).unwrap();
    for _ in 0..3 {
        tick().await;
    }
    assert_eq!(r.events(), vec![("480".to_string(), false, None)]);
    assert!(r.active());
}

#[tokio::test(start_paused = true)]
async fn on_windows_signed_in_follows_active_user_only_while_steam_is_running() {
    let reg = FakeRegistry::new(Ok(Some(35_601_368)));
    let r = rig(Platform::Win32).await.with_registry(reg.clone());
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_tasklist(&[111]);
    r.watch.watch(lib.args("480", 111)).unwrap();

    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
    // G-90.4-2: a signed-in to signed-out flip is held for one tick. A Steam that logs off and
    // exits within that tick is never emitted as signed out.
    reg.set(Ok(Some(0)));
    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
    r.script_tasklist(&[]);
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    assert!(r.events().iter().all(|(_, _, s)| *s != Some(false)));
    // Back, signed in; a one-tick blip of 0 that reads signed in again emits nothing.
    r.script_tasklist(&[111]);
    reg.set(Ok(Some(35_601_368)));
    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
    let before = r.events().len();
    reg.set(Ok(Some(0)));
    tick().await;
    reg.set(Ok(Some(35_601_368)));
    tick().await;
    assert_eq!(r.events().len(), before);
    // A real sign-out is emitted one tick later.
    reg.set(Ok(Some(0)));
    tick().await;
    assert_eq!(r.events().len(), before);
    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(false)))
    );
    // Steam stopped: the registry may still say 0 or an account, but it is not a reading.
    reg.set(Ok(Some(35_601_368)));
    r.script_tasklist(&[]);
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    // A missing value or a read error is unknown, not signed out.
    r.script_tasklist(&[111]);
    reg.set(Ok(None));
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    reg.set(Err(()));
    assert_eq!(r.watch.read(&lib.args("480", 111)).await.signed_in, None);

    // Only ActiveProcess\ActiveUser is ever read (spike 087: never Apps\<id>\Installed).
    let reads = reg.reads.lock().unwrap();
    assert!(!reads.is_empty());
    assert!(reads.iter().all(|(subkey, value)| {
        subkey == "Software\\Valve\\Steam\\ActiveProcess" && value == "ActiveUser"
    }));
}

#[tokio::test(start_paused = true)]
async fn on_linux_signed_in_follows_the_connection_log_only_while_steam_is_running() {
    let r = rig(Platform::Linux).await;
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    r.script_linux_steam(&[111]);
    r.write_connection_log("[2026-11-18 09:00:00] [Logged On, 1, 2] x\n");
    r.watch.watch(lib.args("480", 111)).unwrap();

    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
    // G-90.4-2: a signed-in to signed-out flip is held for one tick. A Steam that logs off and
    // exits within that tick is never emitted as signed out.
    let logged_off =
        "[2026-11-18 09:00:00] [Logged On, 1, 2] x\n[2026-11-18 09:05:00] [Logged Off, 1, 2] x\n";
    r.write_connection_log(logged_off);
    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
    r.script_linux_steam(&[]);
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    assert!(r.events().iter().all(|(_, _, s)| *s != Some(false)));
    // Back and signed in, then a real sign-out: emitted one tick later.
    r.script_linux_steam(&[111]);
    r.write_connection_log("[2026-11-18 09:00:00] [Logged On, 1, 2] x\n");
    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(true)))
    );
    let before = r.events().len();
    r.write_connection_log(logged_off);
    tick().await;
    assert_eq!(r.events().len(), before);
    tick().await;
    assert_eq!(
        r.events().last(),
        Some(&("480".to_string(), false, Some(false)))
    );
    r.script_linux_steam(&[]);
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
    // No connection_log at all is unknown.
    r.script_linux_steam(&[111]);
    std::fs::remove_file(r.steam_root.path().join("logs").join("connection_log.txt")).unwrap();
    tick().await;
    assert_eq!(r.events().last(), Some(&("480".to_string(), false, None)));
}

#[tokio::test(start_paused = true)]
async fn read_fills_steam_running_from_a_pid_probe_on_every_os() {
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    let args = lib.args("480", 111);

    let mac = rig(Platform::Darwin).await;
    mac.script_pgrep(vec![pgrep(Some(0), "111\n")]);
    assert_eq!(mac.watch.read(&args).await.steam_running, Some(true));
    mac.script_pgrep(vec![pgrep(Some(1), "")]);
    assert_eq!(mac.watch.read(&args).await.steam_running, Some(false));

    let linux = rig(Platform::Linux).await;
    linux.script_linux_steam(&[111]);
    assert_eq!(linux.watch.read(&args).await.steam_running, Some(true));
    linux.script_linux_steam(&[]);
    assert_eq!(linux.watch.read(&args).await.steam_running, Some(false));
    // A probe that cannot answer is unknown.
    linux.runner.on("pgrep -x steam", vec![pgrep(Some(2), "")]);
    assert_eq!(linux.watch.read(&args).await.steam_running, None);

    let win = rig(Platform::Win32).await;
    win.script_tasklist(&[111]);
    assert_eq!(win.watch.read(&args).await.steam_running, Some(true));
    win.script_tasklist(&[]);
    assert_eq!(win.watch.read(&args).await.steam_running, Some(false));
}

// ---- a slow probe never overlaps the next tick (Phase 81 truth 15, Phase 80 D-10) ----

/// How long a slow probe blocks, and how many matching calls are slow. 8 s is longer than one 5 s
/// tick but shorter than a real helper's 10 s `ADOPTION_HELPER_TIMEOUT_MS`, so the macOS case is
/// a slowness the production runner allows. A real `pgrep` is cut at 5 s, so the Linux case
/// stands for any tick made slow some other way (pgrep plus file reads on a slow disk).
const SLOW_MS: u64 = 8_000;
const SLOW_CALLS: usize = 2;
// The scenario must miss a tick without exceeding the helper timeout.
const _: () = assert!(SLOW_MS > ADOPTION_TICK_MS && SLOW_MS < ADOPTION_HELPER_TIMEOUT_MS);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Start,
    Finish,
}

type Call = (Edge, tokio::time::Instant, String);

/// Decrements the in-flight counter when the call's future finishes or is dropped, so a future
/// dropped unpolled or mid-sleep cannot leave the counter high.
struct InFlightGuard(Arc<AtomicUsize>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Takes one slow slot if any is left: `true` when a slot was taken. An explicit
/// compare-exchange loop rather than the atomic closure-update method, which newer toolchains
/// deprecate in favour of `try_update` (that name would raise `clippy::incompatible_msrv`
/// against this crate's MSRV).
fn take_slow_slot(left: &AtomicUsize) -> bool {
    let mut current = left.load(Ordering::SeqCst);
    loop {
        let Some(next) = current.checked_sub(1) else {
            return false;
        };
        match left.compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return true,
            Err(seen) => current = seen,
        }
    }
}

/// Wraps the rig's `ScriptedRunner`: answers come from it, but a matching call blocks for
/// `SLOW_MS` of paused time first, and every call is counted and logged in order.
struct SlowRunner {
    scripted: Arc<ScriptedRunner>,
    slow_match: &'static str,
    slow_left: AtomicUsize,
    in_flight: Arc<AtomicUsize>,
    max_in_flight: AtomicUsize,
    log: Arc<Mutex<Vec<Call>>>,
}

impl SlowRunner {
    fn new(scripted: Arc<ScriptedRunner>, slow_match: &'static str, slow_calls: usize) -> Self {
        SlowRunner {
            scripted,
            slow_match,
            slow_left: AtomicUsize::new(slow_calls),
            in_flight: Arc::new(AtomicUsize::new(0)),
            max_in_flight: AtomicUsize::new(0),
            log: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn max_in_flight(&self) -> usize {
        self.max_in_flight.load(Ordering::SeqCst)
    }

    fn in_flight_now(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }

    fn slow_left(&self) -> usize {
        self.slow_left.load(Ordering::SeqCst)
    }

    fn log(&self) -> Vec<Call> {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl ProcessRunner for SlowRunner {
    fn run(&self, program: &str, argv: Vec<String>, timeout: Duration) -> BoxFuture<RunOutput> {
        let key = std::iter::once(program)
            .chain(argv.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        let slow = key.contains(self.slow_match) && take_slow_slot(&self.slow_left);
        // Records the call for `helper_calls()` and carries the scripted output.
        let answer = self.scripted.run(program, argv, timeout);
        // Synchronously, before the future is polled: a second call made while this one is out
        // is counted even if the caller never polls it.
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(now, Ordering::SeqCst);
        self.log.lock().unwrap_or_else(|e| e.into_inner()).push((
            Edge::Start,
            tokio::time::Instant::now(),
            key.clone(),
        ));
        let guard = InFlightGuard(self.in_flight.clone());
        let log = self.log.clone();
        Box::pin(async move {
            if slow {
                tokio::time::sleep(Duration::from_millis(SLOW_MS)).await;
            }
            let out = answer.await;
            log.lock().unwrap_or_else(|e| e.into_inner()).push((
                Edge::Finish,
                tokio::time::Instant::now(),
                key,
            ));
            drop(guard);
            out
        })
    }

    fn spawn_streaming(&self, program: &str, argv: Vec<String>) -> std::io::Result<StreamingChild> {
        self.scripted.spawn_streaming(program, argv)
    }
}

fn ms(t0: tokio::time::Instant, at: tokio::time::Instant) -> u64 {
    at.duration_since(t0).as_millis() as u64
}

/// The first overlap in an ordered Start/Finish log, described; `None` when every call finished
/// before the next one started.
fn overlap_in(log: &[Call], t0: tokio::time::Instant) -> Option<String> {
    let mut open: Option<(&str, u64)> = None;
    for (edge, at, key) in log {
        let at_ms = ms(t0, *at);
        match (edge, open) {
            (Edge::Start, Some((open_key, open_ms))) => {
                return Some(format!(
                    "`{key}` started at {at_ms} ms while `{open_key}` (started {open_ms} ms) was still out"
                ));
            }
            (Edge::Start, None) => open = Some((key, at_ms)),
            (Edge::Finish, Some((open_key, _))) if open_key == key => open = None,
            (Edge::Finish, _) => {
                return Some(format!(
                    "`{key}` finished at {at_ms} ms but it was not the open call"
                ));
            }
        }
    }
    None
}

/// The Start instants, in ms after `t0`, of the calls whose key contains `matching`.
fn starts(log: &[Call], t0: tokio::time::Instant, matching: &str) -> Vec<u64> {
    log.iter()
        .filter(|(e, _, k)| *e == Edge::Start && k.contains(matching))
        .map(|(_, at, _)| ms(t0, *at))
        .collect()
}

/// The Finish instants, in ms after `t0`, of the calls whose key contains `matching`.
fn finishes(log: &[Call], t0: tokio::time::Instant, matching: &str) -> Vec<u64> {
    log.iter()
        .filter(|(e, _, k)| *e == Edge::Finish && k.contains(matching))
        .map(|(_, at, _)| ms(t0, *at))
        .collect()
}

/// Finish minus Start for each matching call. Valid only once `overlap_in` is `None`.
fn durations(log: &[Call], t0: tokio::time::Instant, matching: &str) -> Vec<u64> {
    starts(log, t0, matching)
        .into_iter()
        .zip(finishes(log, t0, matching))
        .map(|(s, f)| f - s)
        .collect()
}

async fn slow_rig(
    platform: Platform,
    slow_match: &'static str,
    slow_calls: usize,
) -> (Rig, Arc<SlowRunner>) {
    let scripted = Arc::new(ScriptedRunner::default());
    let slow = Arc::new(SlowRunner::new(scripted.clone(), slow_match, slow_calls));
    let r = rig_with_runner(
        platform,
        platform == Platform::Darwin,
        scripted,
        slow.clone(),
    )
    .await;
    (r, slow)
}

/// The real adoption task loop, with only the probes faked. The first `SLOW_CALLS` matching
/// probes block `SLOW_MS` (longer than one tick). The loop must keep one evaluation in flight, start
/// the next tick the instant the slow call returns (tokio's `Delay`), never burst to catch up,
/// and go back to its 5 s cadence, still evaluating and adopting.
///
/// With T = `ADOPTION_TICK_MS` and S = `SLOW_MS`: tick1 at T runs to T+S, so tick2 starts at T+S
/// (not 2T), runs to T+2S, so tick3 starts at T+2S, then 2T+2S, 3T+2S and so on.
async fn a_slow_probe_delays_the_next_tick(platform: Platform) {
    const T: u64 = ADOPTION_TICK_MS;
    const S: u64 = SLOW_MS;
    let darwin = platform == Platform::Darwin;
    let (slow_match, expected_signed_in) = if darwin {
        ("--steam-appstate", Some(false))
    } else {
        ("pgrep", None)
    };
    let (r, slow) = slow_rig(platform, slow_match, SLOW_CALLS).await;
    if darwin {
        r.script_pgrep(vec![pgrep(Some(0), "500\n")]);
        // Signed out is probed every tick (D-08).
        r.script_helper("480", vec![helper_ok(0, None, None)]);
    } else {
        r.script_linux_steam(&[500]);
    }
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    let t0 = tokio::time::Instant::now();
    // Steam pid 0: no pid rule.
    r.watch.watch(lib.args("480", 0)).unwrap();
    let at = |ms: u64| t0 + Duration::from_millis(ms);

    // Phase 1: both slow calls and the three fast ticks after them have run.
    tokio::time::sleep_until(at(5 * T + 2 * S + 1_000)).await;
    let log = slow.log();
    assert_eq!(
        slow.max_in_flight(),
        1,
        "two probes were in flight at once: {log:?}"
    );
    assert_eq!(slow.in_flight_now(), 0, "a probe is still out: {log:?}");
    assert_eq!(overlap_in(&log, t0), None, "overlap in the log: {log:?}");
    assert_eq!(
        slow.slow_left(),
        0,
        "the slow calls did not all run: {log:?}"
    );
    let slow_durations = durations(&log, t0, slow_match);
    assert_eq!(
        slow_durations.get(..SLOW_CALLS),
        Some(&[S, S][..]),
        "durations {slow_durations:?}: {log:?}"
    );
    let pin = vec![
        T,
        T + S,
        T + 2 * S,
        2 * T + 2 * S,
        3 * T + 2 * S,
        4 * T + 2 * S,
        5 * T + 2 * S,
    ];
    let tick_starts = starts(&log, t0, "pgrep");
    assert!(
        tick_starts.windows(2).all(|w| w[0] < w[1]),
        "two ticks started at one instant (a catch-up burst): {tick_starts:?}"
    );
    assert_eq!(tick_starts, pin, "tick starts: {log:?}");
    assert_eq!(
        Some(&tick_starts[1]),
        finishes(&log, t0, slow_match).first(),
        "the next tick did not start exactly when the slow call finished: {log:?}"
    );
    if darwin {
        assert_eq!(
            starts(&log, t0, "--steam-appstate"),
            pin,
            "the entry was not evaluated on every completed tick: {log:?}"
        );
    }
    assert_eq!(
        r.events(),
        vec![("480".to_string(), false, expected_signed_in)]
    );
    assert!(r.active());
    assert_eq!(r.watch.watched_app_ids(), vec!["480".to_string()]);

    // Phase 2: Steam rewrites the ACF; the next 5 s tick adopts it.
    lib.write("480", &adopted_acf("480"));
    tokio::time::sleep_until(at(6 * T + 2 * S + 1_000)).await;
    let log = slow.log();
    let mut expected_starts = pin.clone();
    expected_starts.push(6 * T + 2 * S);
    assert_eq!(starts(&log, t0, "pgrep"), expected_starts, "{log:?}");
    assert_eq!(
        r.events(),
        vec![
            ("480".to_string(), false, expected_signed_in),
            ("480".to_string(), true, None),
        ]
    );
    assert!(r.watch.watched_app_ids().is_empty());
    assert!(!r.active());
    assert_eq!(slow.max_in_flight(), 1, "{log:?}");

    // Phase 3: the task has exited, so nothing ticks any more.
    tokio::time::sleep_until(at(60_000)).await;
    assert_eq!(
        starts(&slow.log(), t0, "pgrep"),
        expected_starts,
        "the watch kept ticking after it adopted"
    );
}

#[tokio::test(start_paused = true)]
async fn on_linux_a_slow_pgrep_delays_the_next_tick_and_never_overlaps() {
    a_slow_probe_delays_the_next_tick(Platform::Linux).await;
}

#[tokio::test(start_paused = true)]
async fn on_macos_a_slow_helper_delays_the_next_tick_and_never_overlaps() {
    a_slow_probe_delays_the_next_tick(Platform::Darwin).await;
}

/// Negative control. `read` is the on-demand op (adoption.rs:420-438) that runs outside the tick
/// schedule and writes nothing back, so running beside a tick is by design and not what truth 15
/// forbids. It is used here because it is a real second evaluation on the same
/// `registry.runner()` the tick probes through. That proves the counter and the ordered log sit
/// on the watch's own probe path, and that both report an overlap when one exists.
#[tokio::test(start_paused = true)]
async fn the_in_flight_instrument_sees_a_second_concurrent_evaluation() {
    let (r, slow) = slow_rig(Platform::Linux, "pgrep", 2).await;
    r.script_linux_steam(&[500]);
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    let args = lib.args("480", 0);
    let t0 = tokio::time::Instant::now();
    r.watch.watch(args.clone()).unwrap();

    // Tick1's slow pgrep is out from 5000 to 13000.
    tokio::time::sleep_until(t0 + Duration::from_millis(6_000)).await;
    assert_eq!(slow.in_flight_now(), 1, "{:?}", slow.log());
    assert_eq!(slow.max_in_flight(), 1, "{:?}", slow.log());

    // Its pgrep is the second slow call: [6000, 14000].
    let reading = r.watch.read(&args).await;
    let log = slow.log();
    assert_eq!(slow.max_in_flight(), 2, "{log:?}");
    assert!(overlap_in(&log, t0).is_some(), "{log:?}");
    assert!(!reading.adopted);
}

/// Truth 15, the re-watch half. `unwatch` cancels the old task's token but cannot stop the tick
/// that is already awaiting a slow probe, and a `watch` right after spawns a second task. The two
/// tasks share one tick gate, so the new task's first tick waits for the old tick to finish
/// instead of running a second evaluation beside it (it is delayed, not skipped).
///
/// The assertions are decided inside the old tick's window, [5000, 13000]. Nothing is asserted
/// about which task ticks after 13000: the old task's `select!` is not biased between its
/// cancelled and tick arms, so that count is random.
#[tokio::test(start_paused = true)]
async fn rewatching_while_a_slow_tick_is_in_flight_never_runs_two_evaluations_at_once() {
    const OLD_START: u64 = ADOPTION_TICK_MS;
    const OLD_FINISH: u64 = ADOPTION_TICK_MS + SLOW_MS;
    let (r, slow) = slow_rig(Platform::Linux, "pgrep", 1).await;
    r.script_linux_steam(&[500]);
    let lib = library();
    lib.write("480", &handoff_acf("480"));
    let args = lib.args("480", 0);
    let t0 = tokio::time::Instant::now();
    r.watch.watch(args.clone()).unwrap();

    // Tick1's slow pgrep is out from 5000 to 13000.
    tokio::time::sleep_until(t0 + Duration::from_millis(6_000)).await;
    assert_eq!(slow.in_flight_now(), 1, "{:?}", slow.log());

    // A cleared record followed by a new one, with no await between. The new task's first tick
    // is due at 11000, while the old call is still out.
    assert!(r.watch.unwatch("480"));
    r.watch.watch(args.clone()).unwrap();

    // 12000: the new task's tick is due and is waiting on the gate, the old call is still out.
    tokio::time::sleep_until(t0 + Duration::from_millis(12_000)).await;
    assert_eq!(slow.in_flight_now(), 1, "{:?}", slow.log());
    assert_eq!(starts(&slow.log(), t0, "pgrep"), vec![OLD_START]);

    tokio::time::sleep_until(t0 + Duration::from_millis(22_000)).await;
    let log = slow.log();
    assert_eq!(
        slow.max_in_flight(),
        1,
        "two adoption evaluations ran at once: the re-watch spawned a new task while the old task's slow tick was still in flight: {log:?}"
    );
    assert_eq!(overlap_in(&log, t0), None, "{log:?}");
    let begun = starts(&log, t0, "pgrep");
    assert_eq!(begun.first(), Some(&OLD_START), "{log:?}");
    assert!(
        begun.iter().skip(1).all(|s| *s >= OLD_FINISH),
        "an evaluation started before the old tick finished at {OLD_FINISH} ms: {log:?}"
    );
    // Delayed, not dropped: the new task's delayed tick ran the instant the gate opened.
    assert_eq!(begun.get(1), Some(&OLD_FINISH), "{log:?}");
    assert!(r.active());
}
