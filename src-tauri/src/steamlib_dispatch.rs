//! The Steam library owner in the shell (Phase 89, plans 12 and 13, D-12, D-19, D-21): the `steamlib_*`
//! rustInvoke channels, and the owner's lifecycle.
//!
//! Channels: each validates through its generated Args struct, then calls the Tauri-free `gamelib-steamlib`
//! dispatch on the calling worker thread. There is no sidecar fallback for these channels. The install-state
//! reconcile is not a channel (98.2-20): `steam_reconcile` and the move call the owner's `reconcile` directly.
//!
//! Lifecycle: [`install_steamlib_owner`] opens the owner at boot on the process's store host and the steampoll
//! runtime (a multi-thread one), before the poll host, and installs the facade the channels answer from;
//! [`on_sidecar_ready_steamlib`] resends one full mirror frame when the sidecar says READY (a frame sent before
//! the sidecar existed was dropped); [`on_sidecar_eof_steamlib`] empties the per-boot bridge-running set when the
//! sidecar's stdout ends (90.2-07: the TS tables it mirrors died with the sidecar); [`steamlib_exit_flush`] is the `steamlib` exit drain's body, the owner's
//! last write inside the bound `run_exit` hands the drain. The owner holds its own `steamlib-persist`
//! registrant while a write is pending and a `steamlib-mirror` one while frames are queued, so the drain holds
//! none of its own. A library file that is not a readable store opens as an empty owner that writes nothing.
//!
//! Nothing here formats an argument, path or title into a log line (T-28-04): counts and error kinds only.

use super::*;
use gamelib_app::uninstall::Runner;
use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::shutdown::{global, Shutdown};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::report::{report_detected_fix, DetectedFix, Detector, ReportKey, ReportOp};
use gamelib_steamlib::dispatch::facade;
use gamelib_steamlib::owner::{KnownFixReport, Owner, OwnerHost};
use gamelib_steampoll::host::Notification;
use gamelib_steampoll::profile::SidecarProfile;
use gamelib_store::host::StoreHost;
use std::path::{Path, PathBuf};

pub(crate) fn rpc_steamlib_apply_enrichment(args: &[Value]) -> Result<Value, String> {
    SteamlibApplyEnrichmentArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_apply_enrichment", args)
}

pub(crate) fn rpc_steamlib_bridge_failed(args: &[Value]) -> Result<Value, String> {
    SteamlibBridgeFailedArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_bridge_failed", args)
}
pub(crate) fn rpc_steamlib_install_clear(args: &[Value]) -> Result<Value, String> {
    SteamlibInstallClearArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_install_clear", args)
}

pub(crate) fn rpc_steamlib_install_set(args: &[Value]) -> Result<Value, String> {
    SteamlibInstallSetArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_install_set", args)
}

pub(crate) fn rpc_steamlib_mac_arch(args: &[Value]) -> Result<Value, String> {
    SteamlibMacArchArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_mac_arch", args)
}

pub(crate) fn rpc_steamlib_session_native(args: &[Value]) -> Result<Value, String> {
    SteamlibSessionNativeArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_session_native", args)
}

pub(crate) fn rpc_steamlib_snapshot(args: &[Value]) -> Result<Value, String> {
    SteamlibSnapshotArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_snapshot", args)
}

pub(crate) fn rpc_steamlib_uninstall_observe(args: &[Value]) -> Result<Value, String> {
    SteamlibUninstallObserveArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_uninstall_observe", args)
}

/// The production owner host. Logs counts, appIds and channel names only (T-28-04, T-89-17).
pub(crate) struct ShellSteamLibHost {
    app: AppHandle,
    emitter: TauriFrontendEmitter,
    profile: SidecarProfile,
    locales_dir: PathBuf,
}

/// Offers the Windows version for a Mach-O verdict frame (`[{appId, verdict}]`) that says `"32"`; a `"64"` verdict is
/// already recorded and needs nothing more.
fn offer_32_bit(args: &[Value], offer: fn(Runner, &str)) {
    for payload in args {
        if payload.get("verdict").and_then(Value::as_str) != Some("32") {
            continue;
        }
        if let Some(app_id) = payload.get("appId").and_then(Value::as_str) {
            offer(Runner::Steam, app_id);
        }
    }
}

impl OwnerHost for ShellSteamLibHost {
    fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
        gamelib_core::emitter::FrontendEmitter::emit(&self.emitter, channel, args);
    }

    fn notify(&self, n: Notification) {
        show_translated_notification(&self.app, &self.profile, &self.locales_dir, n);
    }

    fn send_frame(&self, channel: &str, args: Vec<Value>) {
        // 90.2-25: the adoption reading is handled in process by the steamlaunch slice
        // (`adoption::on_adoption_state`); the sidecar's `steamAdoptionState` listener is gone, so it is never sent
        // there. Every other frame goes to the sidecar, dropped when none exists: the boot pull (89-15) and the READY
        // resend cover it.
        if channel == gamelib_steamlib::sink::ADOPTION_STATE_FRAME {
            for payload in &args {
                steamlaunch_dispatch::on_steamlaunch_adoption_event(payload);
            }
            return;
        }
        // 98.3-11: a 32-bit verdict is offered the Windows version in this process; the sidecar never sees the frame.
        if channel == gamelib_steamlib::mac_arch::MAC_ARCH_VERDICT_FRAME {
            return offer_32_bit(&args, mac32_offers::offer);
        }
        engine_dispatch::send_frame_to_sidecar(channel, args);
    }

    fn report_known_fix(&self, report: KnownFixReport) {
        report_known_fix(&report);
    }

    fn log(&self, line: &str) {
        shell_eprintln!("[shell] steamlib: {line}");
    }
}

/// Reports `report` to the known-fix relay when the user shares detected fixes (the owner's host and the bridge
/// install's reporter both reach it here, 95.2-05). Nothing leaves the machine otherwise (T-89-17).
pub(crate) fn report_known_fix(report: &KnownFixReport) {
    report_known_fix_over(
        knownfix_dispatch::knownfix_ctx(),
        shares_detected_fixes(),
        report,
        |ctx, fix, enabled| {
            // The report is a task on a runtime; the calling thread (the owner's effect drain, or an op's worker)
            // is a plain one, on none.
            let _runtime = gamelib_steampoll::runtime::handle().enter();
            report_detected_fix(ctx, fix, enabled);
        },
    );
}

/// `shareDetectedFixes` in the global settings, read fresh at each report (the user can change it while the
/// app runs). Only the boolean `true` turns it on; before the engine context exists it is off.
pub(crate) fn shares_detected_fixes() -> bool {
    let Some(engine) = engine_dispatch::engine_ctx() else {
        return false;
    };
    matches!(
        gamelib_engine::config::global_settings(engine).get("shareDetectedFixes"),
        Some(Value::Bool(true))
    )
}

/// The known-fix crate's detection for an owner report: the key, the op and the detector are the
/// crate's closed sets, so a report outside them is refused here, not sent.
fn detected_fix_of(report: &KnownFixReport) -> Option<DetectedFix> {
    Some(DetectedFix {
        app_id: report.app_id.clone(),
        key: ReportKey::parse(report.key)?,
        op: ReportOp::parse(report.op.as_str())?,
        detector: Detector::parse(report.detector)?,
    })
}

/// Hands `report` to `post` when the user shares detected fixes and a known-fix context exists. Nothing
/// leaves the machine otherwise (T-89-17); the crate re-checks the setting and every other gate.
pub(crate) fn report_known_fix_over(
    ctx: Option<&Arc<KnownFixCtx>>,
    enabled: bool,
    report: &KnownFixReport,
    post: impl FnOnce(&KnownFixCtx, DetectedFix, bool),
) -> bool {
    if !enabled {
        return false;
    }
    let (Some(ctx), Some(fix)) = (ctx, detected_fix_of(report)) else {
        return false;
    };
    post(ctx, fix, enabled);
    true
}

/// Opens the owner over `user_data` on `store_host` and installs it as the process's one owner. A library
/// file that cannot be read as a store (`InvalidData`, or any other open error) is never overwritten: the
/// owner then opens read-only and empty, serving memory and writing nothing (T-89-38). `None` when no owner
/// could be opened at all, or one is already installed. The shell's boot path and its tests call this body.
fn open_and_install(
    store_host: Arc<StoreHost>,
    user_data: &Path,
    clock: Arc<dyn Clock>,
    host: Arc<dyn OwnerHost>,
    shutdown: Shutdown,
) -> Option<Owner> {
    // The steampoll runtime is a multi-thread one: the reconcile passes block on the owner's handle.
    let handle = gamelib_steampoll::runtime::handle();
    let owner = match Owner::open_with_shutdown(
        store_host,
        user_data,
        clock.clone(),
        host.clone(),
        handle.clone(),
        shutdown.clone(),
    ) {
        Ok(owner) => owner,
        Err(e) => {
            shell_eprintln!(
                "[shell] steamlib: the library store cannot be opened ({:?}); serving an empty library from memory and writing nothing",
                e.kind()
            );
            match Owner::open_read_only(clock, host, handle, shutdown) {
                Ok(owner) => owner,
                Err(e) => {
                    shell_eprintln!("[shell] steamlib: no owner installed ({:?})", e.kind());
                    return None;
                }
            }
        }
    };
    if !facade::install(owner.clone()) {
        shell_eprintln!("[shell] steamlib: an owner is already installed");
        return None;
    }
    shell_eprintln!(
        "[shell] steamlib: owner open, {} entries at rev {}",
        owner.len(),
        owner.rev()
    );
    Some(owner)
}

/// Boot: opens the Steam library owner on the process's store host and the steampoll runtime and installs
/// the facade, before the poll host (D-21). Bounded: one file read, no waiting, no process. Until 89-14 the
/// polls still reach the TS handler, and no TS caller uses a `steamlib_*` channel yet (D-16: no flag, no
/// second path).
pub(crate) fn install_steamlib_owner(app: &AppHandle) {
    let Some(mut profile) = SidecarProfile::current() else {
        shell_eprintln!("[shell] steamlib owner not installed: no home directory");
        return;
    };
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    let locales_dir = app_root.join(asset_dir).join("locales");
    profile.locales_dir = Some(locales_dir.clone());
    let user_data = PathBuf::from(&profile.user_data);
    let host = Arc::new(ShellSteamLibHost {
        app: app.clone(),
        emitter: TauriFrontendEmitter(app.clone()),
        profile,
        locales_dir,
    });
    open_and_install(
        Arc::clone(store_boot::host()),
        &user_data,
        Arc::new(SystemClock),
        host,
        global().clone(),
    );
}

/// Sidecar READY: queues one full mirror frame at the owner's current rev (a frame sent before the sidecar
/// existed was dropped). Does nothing without an owner. Never blocks: the mirror writer sends it.
pub(crate) fn on_sidecar_ready_steamlib() {
    if let Some(owner) = facade::current() {
        owner.resend_full();
    }
}

/// Sidecar stdout EOF (90.2-07, ruling 5, T-90.2-16): empties the owner's bridge-running set. The set mirrors the TS
/// `bridgeLaunchesInFlight` and `bridgeLaunchBottles` tables, which died with the sidecar, so no `clear` can ever come
/// for what it holds; left alone it would refuse a Mac Steam restart for the rest of the boot. Only that set is
/// emptied: the Rust session registry's own bridge-session set (96.2-10, plan-time decision Q5) stays, because a
/// session outlives a dead sidecar and keeps refusing the restart while it runs. Logs the count only.
/// Does nothing without an owner. Never blocks: one lock, no I/O.
pub(crate) fn on_sidecar_eof_steamlib() {
    if let Some(owner) = facade::current() {
        let held = owner.clear_bridge_running();
        if held > 0 {
            shell_eprintln!("[shell] steamlib: sidecar gone, cleared {held} bridge-running app(s)");
        }
    }
}

/// The `steamlib` exit drain: writes what the owner has pending, within `bound`. Returns `true` when the
/// write did not land inside the bound, so the caller holds the drain open and the deadline line names it.
/// No owner, or nothing pending, answers `false` at once. It does not rely on the `store` drain.
pub(crate) fn steamlib_exit_flush(bound: Duration) -> bool {
    match facade::current() {
        Some(owner) => !owner.flush(bound),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_steamlib::mirror::MIRROR_FRAME_CHANNEL;
    use gamelib_steamlib::persist::PersistClass;
    use gamelib_store::atomic::{write_atomic, Durability};
    use gamelib_store::host::Writer;
    use gamelib_store::json::parse;
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::sync::Condvar;

    /// The facade is process-wide: tests that install an owner take turns.
    static FACADE: Mutex<()> = Mutex::new(());

    fn facade_turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = FACADE.lock().unwrap_or_else(|e| e.into_inner());
        facade::reset_for_test();
        turn
    }

    /// An owner host that records the mirror frames it is sent.
    #[derive(Default)]
    struct Recording {
        mirror: Mutex<Vec<Value>>,
        other_frames: Mutex<Vec<String>>,
    }

    impl OwnerHost for Recording {
        fn emit_frontend(&self, _channel: &str, _args: Vec<Value>) {}
        fn notify(&self, _n: Notification) {}
        fn send_frame(&self, channel: &str, args: Vec<Value>) {
            if channel == MIRROR_FRAME_CHANNEL {
                self.mirror.lock().unwrap().extend(args.into_iter().take(1));
            } else {
                self.other_frames.lock().unwrap().push(channel.to_string());
            }
        }
        fn report_known_fix(&self, _report: KnownFixReport) {}
        fn log(&self, _line: &str) {}
    }

    fn game(app_id: &str) -> gamelib_store::json::Json {
        parse(
            format!(
                r#"{{"runner":"steam","app_name":"{app_id}","title":"Test Game {app_id}","art_cover":"","art_square":"","is_installed":false,"install":{{}},"canRunOffline":false}}"#
            )
            .as_bytes(),
        )
        .expect("a game entry")
    }

    fn open_over(
        store_host: StoreHost,
        home: &FakeHome,
        recording: &Arc<Recording>,
    ) -> Option<Owner> {
        let host: Arc<dyn OwnerHost> = recording.clone();
        open_and_install(
            Arc::new(store_host),
            &home.root().join("userData"),
            Arc::new(SystemClock),
            host,
            Shutdown::new(),
        )
    }

    #[test]
    fn steamlib_dispatch_only_a_32_bit_verdict_is_offered() {
        static OFFERED: Mutex<Vec<(Runner, String)>> = Mutex::new(Vec::new());
        fn offered(runner: Runner, app: &str) {
            OFFERED.lock().unwrap().push((runner, app.to_string()));
        }
        for payload in [
            json!({ "appId": "220", "verdict": "64" }),
            json!({ "appId": "400" }),
            json!({ "verdict": "32" }),
            json!({ "appId": "620", "verdict": "32" }),
        ] {
            offer_32_bit(&[payload], offered);
        }
        assert_eq!(
            *OFFERED.lock().unwrap(),
            [(Runner::Steam, "620".to_string())]
        );
    }

    #[test]
    fn a_sidecar_ready_resends_one_full_frame_at_the_current_rev() {
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let recording = Arc::new(Recording::default());
        let owner = open_over(StoreHost::new(), &home, &recording).expect("owner installed");
        owner.replace_entries(vec![game("1000"), game("2000")], PersistClass::Skip);
        assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
        recording.mirror.lock().unwrap().clear();

        on_sidecar_ready_steamlib();
        assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
        {
            let frames = recording.mirror.lock().unwrap();
            assert_eq!(frames.len(), 1, "one READY, one frame: {frames:?}");
            assert_eq!(frames[0]["full"], json!(true));
            assert_eq!(frames[0]["rev"], json!(owner.rev()));
            assert_eq!(frames[0]["upserts"].as_array().map(Vec::len), Some(2));
        }

        // A second READY (a restarted sidecar) sends one more: the resend is not suppressed.
        on_sidecar_ready_steamlib();
        assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
        assert_eq!(recording.mirror.lock().unwrap().len(), 2);
        assert!(recording.other_frames.lock().unwrap().is_empty());
        facade::reset_for_test();
    }

    #[test]
    fn a_sidecar_eof_empties_the_bridge_running_set() {
        use gamelib_steamlib::session::BridgeRunningOp;
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let recording = Arc::new(Recording::default());
        let owner = open_over(StoreHost::new(), &home, &recording).expect("owner installed");
        owner.bridge_running("440", BridgeRunningOp::Set);
        assert_eq!(owner.running_bridged_app_id(), 440);

        on_sidecar_eof_steamlib();
        assert_eq!(owner.running_bridged_app_id(), 0);
        // A restarted sidecar's launch sets it again.
        owner.bridge_running("730", BridgeRunningOp::Set);
        assert_eq!(owner.running_bridged_app_id(), 730);
        facade::reset_for_test();
    }

    /// 96.2-10 (Q5): the session's library port reaches the owner in process. A live session answers the Mac Steam restart
    /// check with the TS set's appId beside it (the lowest of the union), a sidecar EOF empties the TS set only so the
    /// session keeps refusing the restart, and `mark_failed` is the owner's own bridge-failed mark.
    #[test]
    fn a_session_flag_reaches_the_owner_and_survives_the_sidecar_eof() {
        use gamelib_steambridge::session::ports::SessionLibrary;
        use gamelib_steamlib::session::BridgeRunningOp;
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let recording = Arc::new(Recording::default());
        let owner = open_over(StoreHost::new(), &home, &recording).expect("owner installed");
        owner.replace_entries(vec![game("206060")], PersistClass::Skip);
        let library = gamelib_steambridge::prod::OwnerSessionLibrary::new(|| None);

        library.set_running("206060", true);
        assert_eq!(owner.running_bridged_app_id(), 206060);
        owner.bridge_running("440", BridgeRunningOp::Set);
        assert_eq!(
            owner.running_bridged_app_id(),
            440,
            "the lowest of the union"
        );

        on_sidecar_eof_steamlib();
        assert_eq!(
            owner.running_bridged_app_id(),
            206060,
            "the sidecar's EOF forgot the TS set and kept the live session"
        );
        assert_eq!(library.title("206060"), "Test Game 206060");
        assert_eq!(library.title("99"), "99");

        tauri::async_runtime::block_on(library.mark_failed("206060"));
        assert_eq!(owner.bridge_failed_ids(), vec!["206060".to_string()]);

        library.set_running("206060", false);
        assert_eq!(owner.running_bridged_app_id(), 0);
        facade::reset_for_test();
    }

    #[test]
    fn the_hooks_are_inert_without_an_owner() {
        let _turn = facade_turn();
        let start = std::time::Instant::now();
        on_sidecar_eof_steamlib();
        on_sidecar_ready_steamlib();
        assert!(!steamlib_exit_flush(Duration::from_millis(3_500)));
        assert!(start.elapsed() < Duration::from_millis(3_500));
    }

    /// A store host whose writes park until the gate opens, so a flush has something it cannot finish.
    struct Gate {
        open: Mutex<bool>,
        wake: Condvar,
    }

    impl Gate {
        fn new() -> Arc<Gate> {
            Arc::new(Gate {
                open: Mutex::new(false),
                wake: Condvar::new(),
            })
        }
        fn open(&self) {
            *self.open.lock().unwrap() = true;
            self.wake.notify_all();
        }
        fn writer(self: &Arc<Gate>) -> Writer {
            let gate = Arc::clone(self);
            Arc::new(move |path, bytes, durability: Durability| {
                let mut open = gate.open.lock().unwrap();
                while !*open {
                    open = gate.wake.wait(open).unwrap();
                }
                drop(open);
                write_atomic(path, bytes, durability)
            })
        }
    }

    /// Opens the gate however the test ends, so a failed assertion cannot park a writer for good.
    struct OpenOnDrop(Arc<Gate>);

    impl Drop for OpenOnDrop {
        fn drop(&mut self) {
            self.0.open();
        }
    }

    #[test]
    fn a_dirty_owner_flushed_with_a_zero_bound_returns_at_once_and_reports_the_overrun() {
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let recording = Arc::new(Recording::default());
        let gate = Gate::new();
        let _release = OpenOnDrop(gate.clone());
        let owner = open_over(StoreHost::with_writer(gate.writer()), &home, &recording)
            .expect("owner installed");
        owner.replace_entries(vec![game("1000")], PersistClass::Coalesced);
        assert!(owner.is_dirty());

        let start = std::time::Instant::now();
        assert!(
            steamlib_exit_flush(Duration::ZERO),
            "the write is parked: the bound passes first, and the drain says so"
        );
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "a zero bound does not wait for the write"
        );

        // The write still lands once it can, and a later flush finds nothing left.
        gate.open();
        assert!(!steamlib_exit_flush(Duration::from_secs(10)));
        assert!(!owner.is_dirty());
        facade::reset_for_test();
    }

    #[test]
    fn a_flush_does_not_rely_on_the_store_drain() {
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let recording = Arc::new(Recording::default());
        let owner = open_over(StoreHost::new(), &home, &recording).expect("owner installed");
        owner.replace_entries(vec![game("1000")], PersistClass::Coalesced);
        // Nothing waited on the store host: the flush itself puts the bytes on disk.
        assert!(!steamlib_exit_flush(Duration::from_secs(10)));
        let file = home
            .root()
            .join("userData")
            .join("store_cache")
            .join("steam_library.json");
        let text = std::fs::read_to_string(file).expect("the library file");
        assert!(text.contains("Test Game 1000"));
        facade::reset_for_test();
    }

    #[test]
    fn a_corrupt_steam_library_opens_empty_and_read_only_and_the_file_is_unchanged() {
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let dir = home.root().join("userData").join("store_cache");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("steam_library.json");
        let corrupt: &[u8] = b"[\"not\", \"an object\"]";
        std::fs::write(&file, corrupt).unwrap();

        let recording = Arc::new(Recording::default());
        let owner = open_over(StoreHost::new(), &home, &recording)
            .expect("a corrupt library still opens an owner");
        assert!(owner.is_empty(), "it serves an empty library");
        assert!(owner.get("1000").is_none());

        // Changes live in memory, and the exit flush neither blocks nor writes.
        owner.replace_entries(vec![game("1000")], PersistClass::Immediate);
        assert!(owner.get("1000").is_some());
        assert!(!steamlib_exit_flush(Duration::from_secs(10)));
        assert_eq!(owner.persist_writes(), 0);
        assert_eq!(std::fs::read(&file).unwrap(), corrupt);
        facade::reset_for_test();
    }

    #[test]
    fn a_second_install_is_refused() {
        let _turn = facade_turn();
        let home = FakeHome::new("gamelib-steamlib-shell-");
        let recording = Arc::new(Recording::default());
        assert!(open_over(StoreHost::new(), &home, &recording).is_some());
        assert!(open_over(StoreHost::new(), &home, &recording).is_none());
        facade::reset_for_test();
    }

    #[test]
    fn a_known_fix_report_goes_out_only_when_the_user_shares_detected_fixes() {
        let report = KnownFixReport {
            app_id: "220".to_string(),
            key: "macArch",
            op: gamelib_steamlib::owner::KnownFixOp::Add,
            detector: "macho",
        };
        let fix = detected_fix_of(&report).expect("the closed sets accept it");
        assert_eq!(fix.app_id, "220");
        assert_eq!(fix.key, ReportKey::MacArch);
        assert_eq!(fix.op, ReportOp::Add);
        assert_eq!(fix.detector, Detector::Macho);

        // Off: nothing is posted, whatever else is in place. (No context exists in a unit test, so the
        // enabled case is shown to stop at the missing context rather than post.)
        let mut posted = 0;
        assert!(!report_known_fix_over(None, false, &report, |_, _, _| {
            posted += 1
        }));
        assert!(!report_known_fix_over(None, true, &report, |_, _, _| {
            posted += 1
        }));
        assert_eq!(posted, 0);

        let outside = KnownFixReport {
            key: "title",
            ..report
        };
        assert!(detected_fix_of(&outside).is_none());
    }
}
