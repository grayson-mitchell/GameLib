//! The Steam install-state reconcile in the shell (98.2-17, ROADMAP 98.2 SC2): library state follows the disk without
//! the sidecar. `gamelib_app::install_reconcile` over the production Rust ops, and the window-focus entry the shell's
//! `Focused(true)` listener calls.
//!
//! Each focus makes one pass and is followed by the bounded passes of `gamelib_app::install_follow_up`, so a removal
//! that ends after the focus pass is seen without another focus. One pass at a time: a focus that arrives while one
//! runs skips its own first pass and still gets its follow-ups. A newer focus takes over from the run that is waiting.
//! Each pass holds a `steam-focus-reconcile` registrant until it returns, starts none once exit has begun and checks no
//! further app after it. The owner's reconcile has its own bound and watches the same token; the Mach-O probe is a
//! bounded helper run.
//!
//! Exit contract: between passes the run waits on the focus's own thread, on a child of the shutdown token that a newer
//! focus or exit cancels, for no longer than the schedule runs. No registrant is held while it waits, so exit waits for
//! nothing. No task, and nothing at boot: the only timer is that wait, and only a focus starts one. Logging: fixed
//! words, counts and appIds, never a path or title.

use super::*;

use gamelib_app::install_follow_up::{run_focus, FocusPort, PassSeen, Wait};
use gamelib_app::install_reconcile::{refresh_install_state, InstallReconcilePort, Level, Line};
use gamelib_core::shutdown::{global, Shutdown};
use gamelib_launch::CancellationToken;
use gamelib_log::Prefix;
use gamelib_steamlib::dispatch::facade;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamsvc::ports::OwnerPort;
use gamelib_steamsvc::refresh::{reconcile_inputs, ReconcileKind};
use gamelib_steamsvc::refresh_inputs::RefreshRoots;
use serde_json::json;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::PoisonError;
use tokio::time::Instant;

/// The registrant one focus pass holds.
const REGISTRANT: &str = "steam-focus-reconcile";

/// Whether a focus pass is running.
static FOCUS_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// The wake token of the newest focus's run.
static CURRENT_RUN: Mutex<Option<CancellationToken>> = Mutex::new(None);

/// The owner's part of one pass over `roots`: the appIds whose native install it found on a Mac, and what it saw.
/// Blocks on the owner's runtime, so call it from a plain thread.
fn reconcile_owner(
    owner: &Owner,
    roots: &RefreshRoots,
    in_flight: &[String],
) -> (Vec<String>, PassSeen) {
    let mut titles = 0;
    let inputs = reconcile_inputs(
        ReconcileKind::Focus,
        roots,
        in_flight,
        || {
            let ids = OwnerPort::game_ids(owner);
            titles = ids.len();
            ids
        },
        owner.host_platform() == HostPlatform::Mac,
    );
    let handle = owner.runtime_handle();
    let mut flipped = Vec::new();
    let mut seen = PassSeen {
        titles,
        changed: 0,
        uninstalling: Vec::new(),
        complete: true,
        stalled: false,
    };
    for input in inputs {
        let reply = handle.block_on(owner.reconcile(input));
        seen.changed += reply.upserts.len();
        seen.complete &= reply.complete && !reply.skipped;
        // A focus reconcile is cut short only by its time bound, or by exit, which ends the run too.
        seen.stalled |= !reply.complete;
        seen.uninstalling.extend(reply.uninstalling);
        flipped.extend(reply.flipped_native);
    }
    (flipped, seen)
}

/// The pass's ports over the shell's own bodies: the library owner, the steampoll ops and the `steamlib_mac_arch` op.
#[derive(Default)]
struct ProdPorts {
    /// What the owner's part saw; `None` when it did not run.
    seen: RefCell<Option<PassSeen>>,
}

impl InstallReconcilePort for ProdPorts {
    fn reconcile(&self) -> Result<Vec<String>, String> {
        // The owner's pass blocks on its runtime, so it cannot run from inside one.
        if tokio::runtime::Handle::try_current().is_ok() {
            return Err("steamlib_reconcile:wrong-thread".to_string());
        }
        let owner = facade::current().ok_or_else(|| "steamlib_reconcile:no-owner".to_string())?;
        let roots = steam_refresh_facts::refresh_roots_now()?;
        let (flipped, seen) =
            reconcile_owner(&owner, &roots, &steam_refresh_facts::in_flight_now());
        *self.seen.borrow_mut() = Some(seen);
        Ok(flipped)
    }

    fn install_polls(&self) -> Result<Vec<String>, String> {
        let status = steampoll_dispatch::rpc_steampoll_status(&[])?;
        Ok(steamsvc_dispatch::active_install_ids(&status)
            .into_iter()
            .collect())
    }

    fn install_path(&self, app_id: &str) -> Option<String> {
        let games = facade::current()?.snapshot().games;
        games
            .iter()
            .find(|game| gamelib_steamlib::entry::app_id_of(game) == Some(app_id))?
            .get("install")?
            .get("install_path")?
            .as_str()
            .map(str::to_string)
    }

    fn mac_arch_needed(&self, app_id: &str) -> Result<bool, String> {
        let reply = gamelib_steamlib::dispatch::dispatch(
            "steamlib_mac_arch",
            &[json!({ "appId": app_id, "op": "check", "source": "native" })],
        )?;
        Ok(reply["needed"] == true)
    }

    fn mac_arch_verdict(&self, install_path: &str) -> Result<Option<String>, String> {
        let reply = gamelib_steampoll::dispatch(
            "steampoll_mac_arch_verdict",
            &[json!({ "installPath": install_path })],
        )?;
        Ok(reply.as_str().map(str::to_string))
    }

    fn apply_verdict(&self, app_id: &str, verdict: &str) -> Result<(), String> {
        gamelib_steamlib::dispatch::dispatch(
            "steamlib_mac_arch",
            &[json!({ "appId": app_id, "op": "verdict", "verdict": verdict })],
        )
        .map(|_| ())
    }

    fn stopping(&self) -> bool {
        global().token().is_cancelled()
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            Level::Info => gamelib_log::Level::Info,
            Level::Warning => gamelib_log::Level::Warning,
        };
        let text = match &line.error {
            Some(error) => format!("{} {error}", line.message),
            None => line.message.clone(),
        };
        gamelib_log::log(Prefix::Steam, level, &text);
    }
}

/// One install-state reconcile and its arch check over [`ProdPorts`], and what the reconcile saw. `None` when it
/// failed, which is already logged.
fn pass_now() -> Option<PassSeen> {
    let ports = ProdPorts::default();
    refresh_install_state(cfg!(target_os = "macos"), &ports);
    ports.seen.into_inner()
}

/// One install-state reconcile and its arch check, now (the TypeScript's `refreshInstallState`). Blocks until both are
/// done and never fails: a refusal is logged and the next focus tries again. Call it from a plain thread, never from a
/// runtime's.
pub(crate) fn refresh_install_state_in_process() {
    pass_now();
}

/// Lets the next focus pass start, however this one ends.
struct Flight<'a>(&'a AtomicBool);

impl Drop for Flight<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Runs `run` as the one focus pass, holding the registrant. Nothing runs, and the answer is `None`, while another
/// pass is in flight or once exit has begun.
fn focus_with<T>(
    in_flight: &AtomicBool,
    shutdown: &Shutdown,
    run: impl FnOnce() -> T,
) -> Option<T> {
    if in_flight.swap(true, Ordering::SeqCst) {
        return None;
    }
    let _flight = Flight(in_flight);
    let _registrant = shutdown.register(REGISTRANT);
    if shutdown.token().is_cancelled() {
        return None;
    }
    Some(run())
}

/// A wake token for a new run, a child of the shutdown token. The run it replaces is cancelled.
fn take_over(current: &Mutex<Option<CancellationToken>>, shutdown: &Shutdown) -> CancellationToken {
    let mine = shutdown.token().child_token();
    let earlier = current
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replace(mine.clone());
    if let Some(earlier) = earlier {
        earlier.cancel();
    }
    mine
}

/// Waits until `deadline`, or until `token` is cancelled (a newer focus, or exit).
async fn wait_or_over(token: &CancellationToken, deadline: Instant) -> Wait {
    tokio::select! {
        biased;
        () = token.cancelled() => Wait::Over,
        () = tokio::time::sleep_until(deadline) => Wait::Due,
    }
}

/// One focus's run over the shell: its passes go through [`focus_with`].
struct FocusRun<'a> {
    focused: Instant,
    in_flight: &'a AtomicBool,
    shutdown: &'a Shutdown,
    pass: &'a dyn Fn() -> Option<PassSeen>,
    wait: &'a dyn Fn(Instant) -> Wait,
}

impl FocusPort for FocusRun<'_> {
    fn since_focus(&self) -> Duration {
        self.focused.elapsed()
    }

    fn wait_until(&self, after_focus: Duration) -> Wait {
        (self.wait)(self.focused + after_focus)
    }

    fn pass(&self) -> Option<PassSeen> {
        focus_with(self.in_flight, self.shutdown, || (self.pass)()).flatten()
    }

    fn log(&self, message: &str) {
        gamelib_log::log(Prefix::Steam, gamelib_log::Level::Info, message);
    }
}

/// Takes over from the run that is waiting, then makes this focus's passes. `pass` and `wait` are the tests' seams.
fn run_from_focus(
    current: &Mutex<Option<CancellationToken>>,
    in_flight: &AtomicBool,
    shutdown: &Shutdown,
    pass: impl Fn() -> Option<PassSeen>,
    wait: impl Fn(&CancellationToken, Instant) -> Wait,
) {
    let token = take_over(current, shutdown);
    run_focus(&FocusRun {
        focused: Instant::now(),
        in_flight,
        shutdown,
        pass: &pass,
        wait: &|deadline| wait(&token, deadline),
    });
}

/// The main window gained focus: a pass now, then the follow-ups. Blocking until the run ends: the listener calls it
/// on its own thread.
pub(crate) fn on_window_focused() {
    run_from_focus(
        &CURRENT_RUN,
        &FOCUS_IN_FLIGHT,
        global(),
        pass_now,
        |token, deadline| tauri::async_runtime::block_on(wait_or_over(token, deadline)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::clock::SystemClock;
    use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
    use gamelib_steamlib::owner::{KnownFixReport, OwnerHost};
    use gamelib_steamlib::persist::PersistClass;
    use gamelib_store::host::StoreHost;
    use gamelib_store::json::Json;
    use gamelib_testutil::FakeHome;
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A second focus while a pass runs starts nothing; one after it ends starts the next.
    #[test]
    fn a_focus_during_a_pass_is_dropped() {
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        let runs = std::sync::atomic::AtomicUsize::new(0);
        let (started_tx, started_rx) = mpsc::channel::<()>();
        let (finish_tx, finish_rx) = mpsc::channel::<()>();

        thread::scope(|scope| {
            let (flight, gate, count, started) = (&in_flight, &shutdown, &runs, started_tx);
            scope.spawn(move || {
                // A channel's receiver is not `Sync`: it moves into the thread.
                let finish_rx = finish_rx;
                focus_with(flight, gate, || {
                    count.fetch_add(1, Ordering::SeqCst);
                    started.send(()).unwrap();
                    finish_rx.recv_timeout(Duration::from_secs(30)).unwrap();
                });
            });
            started_rx.recv_timeout(Duration::from_secs(30)).unwrap();

            focus_with(&in_flight, &shutdown, || {
                runs.fetch_add(1, Ordering::SeqCst);
            });
            assert_eq!(runs.load(Ordering::SeqCst), 1);
            finish_tx.send(()).unwrap();
        });

        focus_with(&in_flight, &shutdown, || {
            runs.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    /// The registrant is held for exactly as long as the pass runs.
    #[test]
    fn a_pass_holds_the_registrant_until_it_returns() {
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        let mut held = Vec::new();

        // `drain` also cancels the token, which the running pass has already passed.
        focus_with(&in_flight, &shutdown, || {
            held = shutdown.drain(Duration::ZERO);
        });

        assert_eq!(held, vec![REGISTRANT]);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// Once exit has begun no pass starts, and the flag is released.
    #[test]
    fn no_pass_starts_once_exit_has_begun() {
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        shutdown.token().cancel();

        let mut ran = false;
        focus_with(&in_flight, &shutdown, || ran = true);

        assert!(!ran);
        assert!(!in_flight.load(Ordering::SeqCst));
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }

    /// Records each push an owner makes to the renderer: the channel and the appId it carries.
    #[derive(Default)]
    struct Pushes(Mutex<Vec<(String, String)>>);

    impl OwnerHost for Pushes {
        fn emit_frontend(&self, channel: &str, args: Vec<Value>) {
            let app_id = args
                .first()
                .and_then(|entry| entry["app_name"].as_str())
                .unwrap_or_default();
            self.0
                .lock()
                .unwrap()
                .push((channel.to_string(), app_id.to_string()));
        }
        fn notify(&self, _n: gamelib_steampoll::host::Notification) {}
        fn send_frame(&self, _channel: &str, _args: Vec<Value>) {}
        fn report_known_fix(&self, _report: KnownFixReport) {}
        fn log(&self, _line: &str) {}
    }

    const APP: &str = "440";

    /// A native library under `home` that holds [`APP`], fully installed. Returns the roots and the manifest's path.
    fn installed_library(home: &std::path::Path) -> (RefreshRoots, std::path::PathBuf) {
        let steamapps = home.join("Steam").join("steamapps");
        std::fs::create_dir_all(&steamapps).expect("steamapps");
        let library = home.join("steam-lib");
        let escaped = library.display().to_string().replace('\\', "\\\\");
        std::fs::write(
            steamapps.join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{escaped}\"\n}}\n}}\n"),
        )
        .expect("libraryfolders.vdf");
        let dir = library.join("steamapps");
        std::fs::create_dir_all(&dir).expect("library steamapps");
        write_app_manifest(
            &dir,
            &AppManifestParams {
                app_id: APP.to_string(),
                installdir: "G440".to_string(),
                name: "Test Game".to_string(),
                size_on_disk: "0".to_string(),
                buildid: None,
                last_owner: None,
                state_flags: Some("4".to_string()),
                bytes: None,
                beta_key: None,
                installed_depots: Vec::new(),
            },
            1_700_000_000,
        )
        .expect("manifest");
        let roots = RefreshRoots {
            steam_root: home.join("Steam").display().to_string(),
            bottle_steamapps_root: None,
            bridge_bottles: Vec::new(),
            bridge_root_by_app: None,
        };
        (roots, dir.join(format!("appmanifest_{APP}.acf")))
    }

    fn installed(owner: &Owner) -> bool {
        owner.get(APP).and_then(|e| e.get("is_installed").cloned()) == Some(Json::Bool(true))
    }

    /// A game Steam finishes removing after the focus pass is shown as not installed by a follow-up, with no second
    /// focus. A pass holds the registrant and a wait holds none.
    #[test]
    fn a_removal_after_the_focus_pass_is_seen_by_a_follow_up() {
        let home = FakeHome::new("gamelib-focus-follow-up-");
        let (roots, manifest) = installed_library(home.root());
        let pushes = Arc::new(Pushes::default());
        let owner = Owner::open_with_shutdown(
            Arc::new(StoreHost::new()),
            &home.root().join("userData"),
            Arc::new(SystemClock),
            pushes.clone(),
            gamelib_steampoll::runtime::handle(),
            Shutdown::new(),
        )
        .expect("a steam owner over the fake home");
        let entry = format!(
            r#"{{"runner":"steam","app_name":"{APP}","title":"Test Game","art_cover":"","art_square":"","is_installed":false,"install":{{}},"canRunOffline":false}}"#
        );
        owner.replace_entries(
            vec![gamelib_store::json::parse(entry.as_bytes()).expect("entry")],
            PersistClass::Skip,
        );
        reconcile_owner(&owner, &roots, &[]);
        assert!(installed(&owner));
        pushes.0.lock().unwrap().clear();

        let current = Mutex::new(None);
        let in_flight = AtomicBool::new(false);
        let shutdown = Shutdown::new();
        let changes = RefCell::new(Vec::new());
        let waits = Cell::new(0);
        run_from_focus(
            &current,
            &in_flight,
            &shutdown,
            || {
                assert_eq!(shutdown.held(), vec![REGISTRANT]);
                let (_, seen) = reconcile_owner(&owner, &roots, &[]);
                changes.borrow_mut().push(seen.changed);
                Some(seen)
            },
            |_, _| {
                assert!(shutdown.held().is_empty());
                waits.set(waits.get() + 1);
                if waits.get() > 1 {
                    return Wait::Over;
                }
                assert!(installed(&owner), "the focus pass left it installed");
                std::fs::remove_file(&manifest).expect("Steam removes the manifest");
                Wait::Due
            },
        );

        assert_eq!(*changes.borrow(), vec![0, 1]);
        assert!(!installed(&owner));
        assert_eq!(
            *pushes.0.lock().unwrap(),
            vec![("pushGameToLibrary".to_string(), APP.to_string())]
        );
    }

    /// A wait nothing interrupts comes due after exactly its time.
    #[tokio::test(start_paused = true)]
    async fn a_wait_comes_due_at_its_time() {
        let shutdown = Shutdown::new();
        let token = shutdown.token().child_token();
        let began = Instant::now();

        let waited = wait_or_over(&token, began + Duration::from_secs(60)).await;

        assert_eq!(waited, Wait::Due);
        assert_eq!(began.elapsed(), Duration::from_secs(60));
    }

    /// Exit ends a wait at once.
    #[tokio::test(start_paused = true)]
    async fn exit_ends_a_wait_with_no_time_passed() {
        let shutdown = Shutdown::new();
        let token = shutdown.token().child_token();
        let began = Instant::now();
        shutdown.token().cancel();

        let waited = wait_or_over(&token, began + Duration::from_secs(60)).await;

        assert_eq!(waited, Wait::Over);
        assert_eq!(began.elapsed(), Duration::ZERO);
    }

    /// A newer focus ends the earlier run's wait at once and nothing else.
    #[tokio::test(start_paused = true)]
    async fn a_new_focus_takes_over_from_a_waiting_run() {
        let current = Mutex::new(None);
        let shutdown = Shutdown::new();
        let earlier = take_over(&current, &shutdown);
        let newer = take_over(&current, &shutdown);
        let began = Instant::now();

        let waited = wait_or_over(&earlier, began + Duration::from_secs(60)).await;

        assert_eq!(waited, Wait::Over);
        assert_eq!(began.elapsed(), Duration::ZERO);
        assert!(!newer.is_cancelled());
        assert!(!shutdown.token().is_cancelled());
    }
}
