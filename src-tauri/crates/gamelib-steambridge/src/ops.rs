//! The op dispatcher (95-01): one entry per `steambridge_*` rustInvoke channel.
//!
//! The shell's handler decodes the generated Args first (the shape zod sent), then hands the raw argument
//! list here, where it is decoded again, strictly: one object, every member known (`deny_unknown_fields`) and
//! every string bounded in UTF-16 code units (zod's `.length`, so the two sides count alike). A payload that
//! fails answers `<op>:bad-args`; an op the crate does not know answers `<op>:unknown-op`, one before the
//! shell installed the context `steambridge:not-ready`, and a panic inside an op `<op>:panic`. Nothing here
//! logs an argument, a path or a record (T-28-04).
//!
//! Every op is synchronous and runs on the shell's rustInvoke worker thread (the crate's sync-entry rule,
//! `lib.rs`).
//!
//! Shutdown (G-95-2, the Rust shutdown contract): an op holds a `steambridge` registrant on the app-wide
//! `BridgeCtx.shutdown` for exactly its duration (a panic included), so an exit drain waits for it within the
//! 3.5 s drain budget, and an overrun is abandoned and named by `run_exit`. This adds no wait of its own. An
//! op that arrives once shutdown has begun answers [`SHUTTING_DOWN`] and does nothing.

use std::panic::AssertUnwindSafe;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::bottle::ops::{
    self as bottle_ops, BOTTLE_DISCARD_OP, BOTTLE_PROVISION_CANCEL_OP, BOTTLE_PROVISION_OP,
    BOTTLE_SETTLE_OP, BOTTLE_STOP_OP,
};
use crate::helper::ops::{
    self as helper_ops, HELPER_ENSURE_OP, HELPER_HOSTING_OP, HELPER_STOP_OP, OTHER_SESSION_OP,
    PLAY_HERE_OP,
};
use crate::install::{self, FinishArgs, InstallArgs};
use crate::launch_exe;
use crate::maintenance::remove_all::{self, RemoveAllCopiesArgs};
use crate::maintenance::uninstall::{self, UninstallArgs};
use crate::maintenance::update::{self, UpdateArgs};
use crate::maintenance::verify::{self, VerifyArgs};
use crate::place::{self, PlaceArgs};
use crate::ports::BridgeCtx;
use crate::redist::{self, RedistInstallArgs};
use crate::session::ops::{self as session_ops, LAUNCH_OP, SESSION_PHASE_OP, SESSION_STOP_OP};

/// Every op, sorted: the `steambridge_*` rustInvoke channels (`RUST_STEAMBRIDGE_*` in
/// `sidecarTransport.ts`) are a subset. A channel retired for lack of a TypeScript sender (96.4-06:
/// `steambridge_helper_stop`, `steambridge_helper_ensure`, `steambridge_redist_install`) keeps its op here for Rust's
/// in-process callers.
pub const OPS: &[&str] = &[
    "steambridge_bottle_discard",
    "steambridge_bottle_provision",
    "steambridge_bottle_provision_cancel",
    "steambridge_bottle_settle",
    "steambridge_bottle_stop",
    "steambridge_drm_prefetch",
    "steambridge_helper_ensure",
    "steambridge_helper_hosting",
    "steambridge_helper_stop",
    "steambridge_install",
    "steambridge_install_finish",
    "steambridge_launch",
    "steambridge_other_session",
    "steambridge_place_shim",
    "steambridge_play_here",
    "steambridge_redist_install",
    "steambridge_remove_all_copies",
    "steambridge_resolve_launch_exe",
    "steambridge_session_phase",
    "steambridge_session_stop",
    "steambridge_uninstall",
    "steambridge_update",
    "steambridge_verify",
];

/// `steambridge_drm_prefetch` (97.1-11, D-15): the install-time warm-up of the DRM downloads, [`crate::drm::prefetch`].
pub const DRM_PREFETCH_OP: &str = "steambridge_drm_prefetch";

/// What an op answers before the shell installed the context.
pub const NOT_READY: &str = "steambridge:not-ready";

/// What an op answers once shutdown has begun: it did nothing.
pub const SHUTTING_DOWN: &str = "steambridge:shutting-down";

/// The longest app id text, in UTF-16 code units. The crate still checks the digits itself, so a
/// non-numeric id answers the op's own refusal rather than a decode failure.
pub const ID_MAX: usize = 64;

/// The length zod's `.length` reports: UTF-16 code units, not bytes or chars.
pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// `steambridge_resolve_launch_exe`'s one argument object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResolveLaunchExeArgs {
    app_id: String,
    offline: bool,
}

/// The op's one argument object, decoded strictly as `T`.
pub(crate) fn decode<T: for<'de> Deserialize<'de>>(op: &str, args: &[Value]) -> Result<T, String> {
    let [first @ Value::Object(_)] = args else {
        return Err(bad_args(op));
    };
    serde_json::from_value(first.clone()).map_err(|_| bad_args(op))
}

/// Runs `op` against `ctx`. `ctx` is `None` before the shell installed it ([`crate::current`]).
pub fn dispatch(op: &str, ctx: Option<&BridgeCtx>, args: &[Value]) -> Result<Value, String> {
    if !OPS.contains(&op) {
        return Err(format!("{op}:unknown-op"));
    }
    let Some(ctx) = ctx else {
        return Err(NOT_READY.to_string());
    };
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    // Held across the op and released on return or unwind: a drain started mid-op names `steambridge`.
    let _registrant = ctx.shutdown.register("steambridge");
    std::panic::catch_unwind(AssertUnwindSafe(|| route(op, ctx, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}

fn route(op: &str, ctx: &BridgeCtx, args: &[Value]) -> Result<Value, String> {
    match op {
        BOTTLE_DISCARD_OP => bottle_ops::discard_op(args),
        BOTTLE_PROVISION_CANCEL_OP => bottle_ops::provision_cancel_op(args),
        BOTTLE_PROVISION_OP => bottle_ops::provision_op(args),
        BOTTLE_SETTLE_OP => bottle_ops::settle_op(args),
        BOTTLE_STOP_OP => bottle_ops::stop_op(args),
        DRM_PREFETCH_OP => crate::drm::prefetch::prefetch_op(args),
        HELPER_HOSTING_OP => helper_ops::hosting_op(args),
        HELPER_STOP_OP => helper_ops::stop_op(args),
        HELPER_ENSURE_OP => helper_ops::ensure_op(args),
        OTHER_SESSION_OP => helper_ops::other_session_op(args),
        PLAY_HERE_OP => helper_ops::play_here_op(args),
        LAUNCH_OP => session_ops::launch_op(args),
        SESSION_PHASE_OP => session_ops::session_phase_op(args),
        SESSION_STOP_OP => session_ops::session_stop_op(args),
        "steambridge_install" => {
            let a: InstallArgs = decode(op, args)?;
            install::install_op(ctx, &a)
        }
        "steambridge_install_finish" => {
            let a: FinishArgs = decode(op, args)?;
            install::finish_op(&a)
        }
        "steambridge_resolve_launch_exe" => {
            let a: ResolveLaunchExeArgs = decode(op, args)?;
            if utf16_len(&a.app_id) > ID_MAX {
                return Err(bad_args(op));
            }
            // A path that is not UTF-8 cannot cross the wire: answer no exe, never a lossy wrong one.
            let exe = launch_exe::resolve_launch_exe(ctx, &a.app_id, a.offline)
                .and_then(|path| path.to_str().map(str::to_string));
            Ok(json!({ "exe": exe }))
        }
        "steambridge_place_shim" => {
            let a: PlaceArgs = decode(op, args)?;
            if !a.within_bounds() {
                return Err(bad_args(op));
            }
            Ok(place::place_shim(ctx, &a).to_json())
        }
        "steambridge_redist_install" => {
            let a: RedistInstallArgs = decode(op, args)?;
            if !a.within_bounds() {
                return Err(bad_args(op));
            }
            redist::install_op(&a)
        }
        "steambridge_remove_all_copies" => {
            let a: RemoveAllCopiesArgs = decode(op, args)?;
            if !a.within_bounds() {
                return Err(bad_args(op));
            }
            remove_all::remove_all_copies_op(ctx, &a)
        }
        "steambridge_uninstall" => {
            let a: UninstallArgs = decode(op, args)?;
            if !a.within_bounds() {
                return Err(bad_args(op));
            }
            uninstall::uninstall_op(ctx, &a)
        }
        "steambridge_update" => {
            let a: UpdateArgs = decode(op, args)?;
            if !a.within_bounds() {
                return Err(bad_args(op));
            }
            update::update_op(ctx, &a)
        }
        "steambridge_verify" => {
            let a: VerifyArgs = decode(op, args)?;
            if !a.within_bounds() {
                return Err(bad_args(op));
            }
            verify::verify_op(ctx, &a)
        }
        _ => Err(format!("{op}:unknown-op")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{BridgePaths, BridgeStore};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    /// A store answering one record for every app.
    struct One(Option<Value>);

    impl BridgeStore for One {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            self.0.clone()
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    /// A store that panics on read, to prove the dispatcher turns a panic into `<op>:panic`.
    struct Panics;

    impl BridgeStore for Panics {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            panic!("scripted panic");
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    fn ctx(home: &Path, store: Arc<dyn BridgeStore>) -> BridgeCtx {
        BridgeCtx {
            store,
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: PathBuf::from("steam_api.dll"),
                built_shim64: PathBuf::from("steam_api64.dll"),
            },
            scans: Arc::new(crate::prod::InProcessScans),
            cm: Arc::new(crate::ports::test_support::NoCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    const OP: &str = "steambridge_resolve_launch_exe";
    const PLACE_OP: &str = "steambridge_place_shim";

    fn record() -> Value {
        json!({ "launchTarget": { "executable": "Bin\\g.exe", "installdir": "Game" } })
    }

    const REDIST_OP: &str = "steambridge_redist_install";

    const INSTALL_OP: &str = "steambridge_install";
    const FINISH_OP: &str = "steambridge_install_finish";
    const REMOVE_ALL_OP: &str = "steambridge_remove_all_copies";
    const UNINSTALL_OP: &str = "steambridge_uninstall";
    const UPDATE_OP: &str = "steambridge_update";
    const VERIFY_OP: &str = "steambridge_verify";

    #[test]
    fn the_op_list_is_sorted_and_names_all_twenty_three_ops() {
        assert_eq!(
            OPS,
            &[
                BOTTLE_DISCARD_OP,
                BOTTLE_PROVISION_OP,
                BOTTLE_PROVISION_CANCEL_OP,
                BOTTLE_SETTLE_OP,
                BOTTLE_STOP_OP,
                DRM_PREFETCH_OP,
                HELPER_ENSURE_OP,
                HELPER_HOSTING_OP,
                HELPER_STOP_OP,
                INSTALL_OP,
                FINISH_OP,
                LAUNCH_OP,
                OTHER_SESSION_OP,
                PLACE_OP,
                PLAY_HERE_OP,
                REDIST_OP,
                REMOVE_ALL_OP,
                OP,
                SESSION_PHASE_OP,
                SESSION_STOP_OP,
                UNINSTALL_OP,
                UPDATE_OP,
                VERIFY_OP
            ]
        );
        let mut sorted = OPS.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, OPS);
    }

    #[test]
    fn the_stored_target_answers_its_path() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(Some(record()))));
        let out = dispatch(OP, Some(&c), &[json!({ "appId": "70", "offline": true })]).unwrap();
        let exe = out["exe"].as_str().expect("a string exe").to_string();
        let expected = home
            .path()
            .join("Library")
            .join("Application Support")
            .join("CrossOver")
            .join("Bottles")
            .join("GameLibSteamBridge-70")
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
            .join("common")
            .join("Game")
            .join("Bin")
            .join("g.exe");
        assert_eq!(PathBuf::from(exe), expected);
        assert_eq!(out.as_object().unwrap().len(), 1);
    }

    #[test]
    fn an_absent_record_answers_a_null_exe() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let out = dispatch(OP, Some(&c), &[json!({ "appId": "70", "offline": false })]).unwrap();
        assert_eq!(out, json!({ "exe": null }));
    }

    #[test]
    fn a_non_numeric_app_id_answers_a_null_exe() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(Some(record()))));
        let out = dispatch(OP, Some(&c), &[json!({ "appId": "7x", "offline": true })]).unwrap();
        assert_eq!(out, json!({ "exe": null }));
    }

    #[test]
    fn an_unsafe_installdir_answers_a_null_exe() {
        let home = tempfile::tempdir().unwrap();
        let bad = json!({ "launchTarget": { "executable": "g.exe", "installdir": "../x" } });
        let c = ctx(home.path(), Arc::new(One(Some(bad))));
        let out = dispatch(OP, Some(&c), &[json!({ "appId": "70", "offline": true })]).unwrap();
        assert_eq!(out, json!({ "exe": null }));
    }

    #[test]
    fn a_malformed_payload_answers_bad_args() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(Some(record()))));
        let long = "9".repeat(ID_MAX + 1);
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(null)],
            vec![json!([])],
            vec![json!({})],
            vec![json!({ "appId": "70" })],
            vec![json!({ "offline": true })],
            vec![json!({ "appId": 70, "offline": true })],
            vec![json!({ "appId": "70", "offline": "yes" })],
            vec![json!({ "appId": long, "offline": true })],
            vec![
                json!({ "appId": "70", "offline": true }),
                json!({ "appId": "70", "offline": true }),
            ],
        ];
        for args in bad {
            assert_eq!(
                dispatch(OP, Some(&c), &args),
                Err(format!("{OP}:bad-args")),
                "{args:?}"
            );
        }
    }

    #[test]
    fn a_planted_unknown_member_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(Some(record()))));
        let args = [json!({ "appId": "70", "offline": true, "bottle": "../../x" })];
        assert_eq!(dispatch(OP, Some(&c), &args), Err(format!("{OP}:bad-args")));
    }

    #[test]
    fn an_unknown_op_and_a_missing_context_answer_their_words() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        assert_eq!(
            dispatch("steambridge_nope", Some(&c), &[]),
            Err("steambridge_nope:unknown-op".to_string())
        );
        assert_eq!(
            dispatch("steambridge_nope", None, &[]),
            Err("steambridge_nope:unknown-op".to_string())
        );
        assert_eq!(
            dispatch(OP, None, &[json!({ "appId": "70", "offline": true })]),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn a_panic_inside_an_op_answers_the_panic_word() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(Panics));
        let out = dispatch(OP, Some(&c), &[json!({ "appId": "70", "offline": true })]);
        assert_eq!(out, Err(format!("{OP}:panic")));
    }

    fn place_call(app_id: &str, exe: &str) -> Value {
        json!({ "appId": app_id, "gameExePath": exe })
    }

    #[test]
    fn a_placement_with_a_non_numeric_app_id_answers_an_error_status_not_a_refusal() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let out = dispatch(PLACE_OP, Some(&c), &[place_call("7x", "/b/g.exe")]).unwrap();
        assert_eq!(
            out,
            json!({ "status": "error", "error": "Invalid appId: \"7x\"" })
        );
    }

    #[test]
    fn a_placement_outside_the_bottle_answers_an_error_status_before_any_read() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let out = dispatch(PLACE_OP, Some(&c), &[place_call("70", "/elsewhere/g.exe")]).unwrap();
        assert_eq!(out["status"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap()
            .contains("outside the bridge bottle"));
        let unsafe_bottle =
            json!({ "appId": "70", "gameExePath": "/b/g.exe", "bottleName": "../x" });
        let out = dispatch(PLACE_OP, Some(&c), &[unsafe_bottle]).unwrap();
        assert_eq!(out["error"], "Invalid bottle name: \"../x\"");
    }

    #[test]
    fn a_malformed_placement_payload_answers_bad_args() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let long = "9".repeat(ID_MAX + 1);
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!({})],
            vec![json!({ "appId": "70" })],
            vec![json!({ "gameExePath": "/b/g.exe" })],
            vec![place_call(&long, "/b/g.exe")],
            vec![json!({ "appId": 70, "gameExePath": "/b/g.exe" })],
            vec![
                json!({ "appId": "70", "gameExePath": "/b/g.exe", "persistedInterfaceVersions": { "a": 1 } }),
            ],
            vec![
                json!({ "appId": "70", "gameExePath": "/b/g.exe", "persistedOriginalFingerprints": { "k": { "size": 1 } } }),
            ],
            vec![place_call("70", "/b/g.exe"), place_call("70", "/b/g.exe")],
        ];
        for args in bad {
            assert_eq!(
                dispatch(PLACE_OP, Some(&c), &args),
                Err(format!("{PLACE_OP}:bad-args")),
                "{args:?}"
            );
        }
    }

    #[test]
    fn a_planted_shim_path_is_refused_the_built_shims_are_never_an_argument() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        for member in [
            "shimSourcePath",
            "shim64SourcePath",
            "builtShim86",
            "builtShim64",
        ] {
            let mut args = place_call("70", "/b/g.exe");
            args[member] = json!("/tmp/evil.dll");
            assert_eq!(
                dispatch(PLACE_OP, Some(&c), &[args]),
                Err(format!("{PLACE_OP}:bad-args")),
                "{member}"
            );
        }
    }

    /// A scans port that signals the first `steam_api_imports` call, then blocks until released, and
    /// counts every call of any kind.
    struct GatedScans {
        entered: std::sync::mpsc::Sender<()>,
        release: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
        calls: std::sync::atomic::AtomicUsize,
    }

    impl crate::ports::PeScans for GatedScans {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = self.entered.send(());
            let _ = self.release.lock().unwrap().recv();
            Err("gated".to_string())
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("gated".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(json!({ "real": path, "reason": null }))
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("gated".to_string())
        }
        fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("gated".to_string())
        }
    }

    /// A store that counts every call.
    struct CountingStore(std::sync::atomic::AtomicUsize);

    impl BridgeStore for CountingStore {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            None
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("read-only".to_string())
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_op_holds_the_steambridge_registrant_for_its_duration() {
        use gamelib_core::shutdown::Shutdown;
        use std::time::Duration;

        let dir = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(dir.path()).unwrap();
        let game = gamelib_steaminstall::bridge_facts::bottle_dir(&home, "GameLibSteamBridge-70")
            .join("drive_c")
            .join("Game");
        std::fs::create_dir_all(&game).unwrap();
        let exe = game.join("Game.exe");
        std::fs::write(&exe, b"MZ").unwrap();

        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let scans = Arc::new(GatedScans {
            entered: entered_tx,
            release: std::sync::Mutex::new(release_rx),
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let shutdown = Shutdown::new();
        let mut c = ctx(&home, Arc::new(One(None)));
        c.scans = scans;
        c.shutdown = shutdown.clone();

        let call = place_call("70", &exe.to_string_lossy());
        let worker = std::thread::spawn(move || dispatch(PLACE_OP, Some(&c), &[call]));
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the scan was entered");
        assert_eq!(shutdown.drain(Duration::from_millis(50)), ["steambridge"]);
        release_tx.send(()).unwrap();
        let _ = worker.join().expect("the op returned");
        assert_eq!(
            shutdown.drain(Duration::from_millis(50)),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn an_op_after_shutdown_began_is_refused() {
        use gamelib_core::shutdown::Shutdown;
        use std::sync::atomic::Ordering;
        use std::time::Duration;

        let home = tempfile::tempdir().unwrap();
        let (entered_tx, _entered_rx) = std::sync::mpsc::channel();
        let (_release_tx, release_rx) = std::sync::mpsc::channel();
        let scans = Arc::new(GatedScans {
            entered: entered_tx,
            release: std::sync::Mutex::new(release_rx),
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let store = Arc::new(CountingStore(std::sync::atomic::AtomicUsize::new(0)));
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), store.clone());
        c.scans = scans.clone();
        c.shutdown = shutdown.clone();
        assert!(shutdown.drain(Duration::ZERO).is_empty());

        let out = dispatch(OP, Some(&c), &[json!({ "appId": "70", "offline": false })]);
        assert_eq!(out, Err(SHUTTING_DOWN.to_string()));
        let out = dispatch(PLACE_OP, Some(&c), &[place_call("70", "/b/g.exe")]);
        assert_eq!(out, Err(SHUTTING_DOWN.to_string()));
        assert_eq!(store.0.load(Ordering::SeqCst), 0);
        assert_eq!(scans.calls.load(Ordering::SeqCst), 0);
        assert_eq!(SHUTTING_DOWN, "steambridge:shutting-down");
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// 97.1-11 (STM-05): a DRM prefetch that arrives once shutdown has begun answers the one refusal every steambridge op
    /// answers, and the host is not asked for its steps: nothing is built, fetched or held.
    #[test]
    fn a_drm_prefetch_after_shutdown_began_answers_shutting_down_and_asks_for_no_steps() {
        use crate::drm::prefetch::{install_for_test, reset_for_test, PrefetchHost, SLOT_TURN};
        use gamelib_core::shutdown::Shutdown;
        use gamelib_steaminstall::ports::Frontend;
        use std::sync::atomic::Ordering;
        use std::time::Duration;

        struct Quiet;
        impl Frontend for Quiet {
            fn emit(&self, _channel: &str, _payload: Value) {}
            fn bus(&self, _event: &str, _payload: Value) {}
        }

        let _turn = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        install_for_test(Arc::new(PrefetchHost {
            steps: Box::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                None
            }),
            frontend: Arc::new(Quiet),
            app_folder: PathBuf::from("app-folder"),
            shutdown: Shutdown::new(),
        }));
        let home = tempfile::tempdir().unwrap();
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), Arc::new(One(None)));
        c.shutdown = shutdown.clone();
        let call = json!({ "appId": "219990", "drmWrapper": "steamstub", "cegMarkers": [] });
        // Before the quit the op reaches the host (which has no steps yet, so it is not ready), and holds nothing after.
        assert_eq!(
            dispatch(DRM_PREFETCH_OP, Some(&c), std::slice::from_ref(&call)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        // After it, the dispatcher refuses before the host is asked.
        assert_eq!(
            dispatch(DRM_PREFETCH_OP, Some(&c), &[call]),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        reset_for_test();
    }

    #[test]
    fn the_place_op_answers_not_ready_before_the_boot() {
        assert_eq!(
            dispatch(PLACE_OP, None, &[place_call("70", "/b/g.exe")]),
            Err(NOT_READY.to_string())
        );
    }

    fn redist_call(app_id: &str, bottle: &str) -> Value {
        json!({ "appId": app_id, "bottleSettings": { "wineCrossoverBottle": bottle } })
    }

    #[test]
    fn a_malformed_redist_payload_answers_bad_args() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let good = || redist_call("70", "GameLibSteamBridge-70");
        let with = |k: &str, v: Value| {
            let mut a = good();
            a[k] = v;
            a
        };
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(null)],
            vec![json!([])],
            vec![json!({})],
            vec![json!({ "appId": "70" })],
            vec![json!({ "bottleSettings": {} })],
            // an unknown member, including a planted bottle or a shim path
            vec![with("bottleName", json!("GameLibSteamBridge-71"))],
            vec![with("bottle", json!("../x"))],
            // wrong types
            vec![with("allowLogon", json!("yes"))],
            vec![with("wineserverBinDir", json!(5))],
            vec![redist_call("7x", "GameLibSteamBridge-7x")],
            vec![json!({ "appId": 70, "bottleSettings": {} })],
            // an over-long id, and a bin dir that is relative, holds a NUL or is over-long
            vec![redist_call(&"9".repeat(ID_MAX + 1), "GameLibSteamBridge-9")],
            vec![with("wineserverBinDir", json!("relative/bin"))],
            vec![with("wineserverBinDir", json!("/opt/cx\u{0}/bin"))],
            vec![with(
                "wineserverBinDir",
                json!(format!("/{}", "a".repeat(4096))),
            )],
            // a settings bottle other than the one the app id names, the bare shared bottle among them
            vec![redist_call("70", "GameLibSteamBridge-71")],
            vec![redist_call("70", "GameLibSteamBridge")],
            vec![redist_call("70", "Steam")],
            vec![json!({ "appId": "70", "bottleSettings": {} })],
            vec![json!({ "appId": "70", "bottleSettings": null })],
            // two objects
            vec![good(), good()],
        ];
        for args in bad {
            assert_eq!(
                dispatch(REDIST_OP, Some(&c), &args),
                Err(format!("{REDIST_OP}:bad-args")),
                "{args:?}"
            );
        }
    }

    #[test]
    fn the_redist_op_answers_not_ready_before_the_redist_boot() {
        let _turn = crate::redist::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::redist::reset_for_test();
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        assert_eq!(
            dispatch(
                REDIST_OP,
                Some(&c),
                &[redist_call("70", "GameLibSteamBridge-70")]
            ),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            dispatch(
                REDIST_OP,
                None,
                &[redist_call("70", "GameLibSteamBridge-70")]
            ),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn a_redist_op_after_shutdown_began_is_refused() {
        use gamelib_core::shutdown::Shutdown;
        use std::time::Duration;
        let home = tempfile::tempdir().unwrap();
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), Arc::new(One(None)));
        c.shutdown = shutdown.clone();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        assert_eq!(
            dispatch(
                REDIST_OP,
                Some(&c),
                &[redist_call("70", "GameLibSteamBridge-70")]
            ),
            Err(SHUTTING_DOWN.to_string())
        );
    }

    fn uninstall_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "removal": {
                "knownInstalls": null,
                "selfKey": format!("steam:{app_id}"),
                "protectedRoots": ["/home/u"],
                "protectedNames": []
            },
            "observe": { "roots": { "steamRoot": "/steam" }, "bridgeAuthoritative": false }
        })
    }

    #[test]
    fn a_malformed_uninstall_payload_answers_bad_args() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let with = |k: &str, v: Value| {
            let mut a = uninstall_call("70");
            a[k] = v;
            a
        };
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(null)],
            vec![json!([])],
            vec![json!({})],
            vec![json!({ "appId": "70" })],
            // a planted bottle, or any other unknown member
            vec![with("bottle", json!("GameLibSteamBridge-71"))],
            vec![with("bottleName", json!("GameLibSteamBridge"))],
            // wrong types and bounds
            vec![with("appId", json!(70))],
            vec![with("appId", json!("9".repeat(ID_MAX + 1)))],
            vec![with(
                "observe",
                json!({ "roots": "/steam", "bridgeAuthoritative": false }),
            )],
            vec![with("observe", json!({ "roots": {} }))],
            vec![with("removal", json!({ "selfKey": "k" }))],
            vec![uninstall_call("70"), uninstall_call("70")],
        ];
        for args in bad {
            assert_eq!(
                dispatch(UNINSTALL_OP, Some(&c), &args),
                Err(format!("{UNINSTALL_OP}:bad-args")),
                "{args:?}"
            );
        }
    }

    #[test]
    fn the_uninstall_op_answers_not_ready_before_its_contexts_and_after_shutdown_its_word() {
        use gamelib_core::shutdown::Shutdown;
        use std::time::Duration;
        let _i = crate::install::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _m = crate::maintenance::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::install::reset_for_test();
        crate::maintenance::reset_for_test();
        let home = tempfile::tempdir().unwrap();
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), Arc::new(One(None)));
        c.shutdown = shutdown.clone();
        assert_eq!(
            dispatch(UNINSTALL_OP, Some(&c), &[uninstall_call("70")]),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            dispatch(UNINSTALL_OP, None, &[uninstall_call("70")]),
            Err(NOT_READY.to_string())
        );
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        assert_eq!(
            dispatch(UNINSTALL_OP, Some(&c), &[uninstall_call("70")]),
            Err(SHUTTING_DOWN.to_string())
        );
    }

    fn remove_all_call(app_name: &str) -> Value {
        json!({
            "appName": app_name,
            "removal": {
                "knownInstalls": null,
                "selfKey": format!("steam:{app_name}"),
                "protectedRoots": ["/home/u"],
                "protectedNames": []
            },
            "observe": { "roots": { "steamRoot": "/steam" }, "bridgeAuthoritative": false }
        })
    }

    #[test]
    fn a_malformed_remove_all_copies_payload_answers_bad_args() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let with = |k: &str, v: Value| {
            let mut a = remove_all_call("70");
            a[k] = v;
            a
        };
        let bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(null)],
            vec![json!([])],
            vec![json!({})],
            vec![json!({ "appName": "70" })],
            // a planted bottle, the uninstall's own member, or any other unknown member
            vec![with("bottle", json!("GameLibSteamBridge-71"))],
            vec![with("appId", json!("70"))],
            // wrong types and bounds
            vec![with("appName", json!(70))],
            vec![with("appName", json!("9".repeat(ID_MAX + 1)))],
            vec![with(
                "observe",
                json!({ "roots": "/steam", "bridgeAuthoritative": false }),
            )],
            vec![with("removal", json!({ "selfKey": "k" }))],
            vec![remove_all_call("70"), remove_all_call("70")],
        ];
        for args in bad {
            assert_eq!(
                dispatch(REMOVE_ALL_OP, Some(&c), &args),
                Err(format!("{REMOVE_ALL_OP}:bad-args")),
                "{args:?}"
            );
        }
    }

    #[test]
    fn the_remove_all_copies_op_answers_not_ready_before_its_contexts_and_after_shutdown_its_word()
    {
        use gamelib_core::shutdown::Shutdown;
        use std::time::Duration;
        let _i = crate::install::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _m = crate::maintenance::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::install::reset_for_test();
        crate::maintenance::reset_for_test();
        let home = tempfile::tempdir().unwrap();
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), Arc::new(One(None)));
        c.shutdown = shutdown.clone();
        assert_eq!(
            dispatch(REMOVE_ALL_OP, Some(&c), &[remove_all_call("70")]),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            dispatch(REMOVE_ALL_OP, None, &[remove_all_call("70")]),
            Err(NOT_READY.to_string())
        );
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        assert_eq!(
            dispatch(REMOVE_ALL_OP, Some(&c), &[remove_all_call("70")]),
            Err(SHUTTING_DOWN.to_string())
        );
    }

    fn update_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "running": false,
            "unattended": false,
            "optInDlc": null,
            "redistSkipped": "no engine"
        })
    }

    fn verify_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "running": false,
            "busy": false,
            "redistSkipped": "no engine"
        })
    }

    /// 95.3-10: a malformed update or verify payload answers its own `bad-args`, before any context is read.
    #[test]
    fn a_malformed_update_or_verify_payload_answers_bad_args() {
        let home = tempfile::tempdir().unwrap();
        let c = ctx(home.path(), Arc::new(One(None)));
        let with = |mut call: Value, k: &str, v: Value| {
            call[k] = v;
            vec![call]
        };
        let both = |call: Value| {
            with(
                call,
                "bottleSettings",
                json!({ "wineCrossoverBottle": "x" }),
            )
        };
        let none = |mut call: Value| {
            call.as_object_mut().unwrap().remove("redistSkipped");
            vec![call]
        };
        let update_bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(null)],
            vec![json!({})],
            vec![json!({ "appId": "70" })],
            with(update_call("70"), "bottle", json!("GameLibSteamBridge-70")),
            with(update_call("70"), "appId", json!(70)),
            with(update_call("70"), "appId", json!("9".repeat(ID_MAX + 1))),
            with(update_call("70"), "optInDlc", json!(["1", "1"])),
            with(update_call("70"), "optInDlc", json!(["1x"])),
            with(update_call("70"), "wineserverBinDir", json!("/bin")),
            both(update_call("70")),
            none(update_call("70")),
            vec![update_call("70"), update_call("70")],
        ];
        for args in update_bad {
            assert_eq!(
                dispatch(UPDATE_OP, Some(&c), &args),
                Err(format!("{UPDATE_OP}:bad-args")),
                "{args:?}"
            );
        }
        let verify_bad: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(null)],
            vec![json!({})],
            vec![json!({ "appId": "70", "running": false })],
            with(verify_call("70"), "bottleName", json!("GameLibSteamBridge")),
            with(verify_call("70"), "busy", json!("no")),
            with(verify_call("70"), "appId", json!("9".repeat(ID_MAX + 1))),
            with(verify_call("70"), "wineserverBinDir", json!("/bin")),
            both(verify_call("70")),
            none(verify_call("70")),
            vec![verify_call("70"), verify_call("70")],
        ];
        for args in verify_bad {
            assert_eq!(
                dispatch(VERIFY_OP, Some(&c), &args),
                Err(format!("{VERIFY_OP}:bad-args")),
                "{args:?}"
            );
        }
    }

    /// 95.3-10: with no maintenance or install context an update or verify answers `not-ready`, and after shutdown
    /// its word.
    #[test]
    fn the_update_and_verify_ops_answer_not_ready_before_their_contexts() {
        use gamelib_core::shutdown::Shutdown;
        use std::time::Duration;
        let _i = crate::install::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _m = crate::maintenance::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::install::reset_for_test();
        crate::maintenance::reset_for_test();
        let home = tempfile::tempdir().unwrap();
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), Arc::new(One(None)));
        c.shutdown = shutdown.clone();
        for (op, call) in [
            (UPDATE_OP, update_call("70")),
            (VERIFY_OP, verify_call("70")),
        ] {
            assert_eq!(
                dispatch(op, Some(&c), std::slice::from_ref(&call)),
                Err(NOT_READY.to_string()),
                "{op}"
            );
            assert_eq!(
                dispatch(op, None, &[call]),
                Err(NOT_READY.to_string()),
                "{op}"
            );
        }
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        for (op, call) in [
            (UPDATE_OP, update_call("70")),
            (VERIFY_OP, verify_call("70")),
        ] {
            assert_eq!(
                dispatch(op, Some(&c), &[call]),
                Err(SHUTTING_DOWN.to_string()),
                "{op}"
            );
        }
    }
    /// 96.1-06: the bottle ops answer `not-ready` before the bottle context is installed (with or without the bridge
    /// context), refuse a malformed payload before that, and answer `shutting-down` once shutdown began.
    #[test]
    fn the_bottle_ops_answer_not_ready_bad_args_and_shutting_down() {
        use gamelib_core::shutdown::Shutdown;
        use std::time::Duration;
        let _turn = crate::bottle::slot_turn();
        crate::bottle::reset_for_test();
        let home = tempfile::tempdir().unwrap();
        let shutdown = Shutdown::new();
        let mut c = ctx(home.path(), Arc::new(One(None)));
        c.shutdown = shutdown.clone();
        let facts = json!({
            "protectedNames": [], "drmRunnerBinDir": null,
            "registeredWineserverBin": null, "hintWineBins": []
        });
        let stop = json!({ "appId": "206060", "mode": "stop", "facts": facts });
        assert_eq!(
            dispatch(BOTTLE_STOP_OP, Some(&c), std::slice::from_ref(&stop)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            dispatch(BOTTLE_STOP_OP, None, std::slice::from_ref(&stop)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            dispatch(BOTTLE_STOP_OP, Some(&c), &[json!({ "appId": "206060" })]),
            Err("steambridge_bottle_stop:bad-args".to_string())
        );
        let settle = json!({ "action": "cancel", "appId": "206060" });
        assert_eq!(
            dispatch(BOTTLE_SETTLE_OP, Some(&c), std::slice::from_ref(&settle)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            dispatch(BOTTLE_SETTLE_OP, Some(&c), &[json!({ "action": "cancel" })]),
            Err("steambridge_bottle_settle:bad-args".to_string())
        );
        // 96.1-07: the provision, its cancel and the discard.
        let provision = json!({ "bottleName": "GameLibSteamBridge-206060",
            "hintWineBins": [] });
        let cancel = json!({ "cancelId": "c-1" });
        let discard = json!({ "bottleName": "GameLibSteamBridge-206060" });
        for (op, payload) in [
            (BOTTLE_PROVISION_OP, &provision),
            (BOTTLE_PROVISION_CANCEL_OP, &cancel),
            (BOTTLE_DISCARD_OP, &discard),
        ] {
            assert_eq!(
                dispatch(op, Some(&c), std::slice::from_ref(payload)),
                Err(NOT_READY.to_string()),
                "{op}"
            );
            assert_eq!(
                dispatch(op, Some(&c), &[json!({ "surprise": 1 })]),
                Err(format!("{op}:bad-args")),
                "{op}"
            );
        }
        assert!(shutdown.drain(Duration::ZERO).is_empty(), "nothing held");
        shutdown.token().cancel();
        assert_eq!(
            dispatch(BOTTLE_STOP_OP, Some(&c), &[stop]),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(
            dispatch(BOTTLE_SETTLE_OP, Some(&c), &[settle]),
            Err(SHUTTING_DOWN.to_string())
        );
        for (op, payload) in [
            (BOTTLE_PROVISION_OP, provision),
            (BOTTLE_PROVISION_CANCEL_OP, cancel),
            (BOTTLE_DISCARD_OP, discard),
        ] {
            assert_eq!(
                dispatch(op, Some(&c), &[payload]),
                Err(SHUTTING_DOWN.to_string()),
                "{op}"
            );
        }
    }
}
