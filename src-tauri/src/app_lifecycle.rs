//! Handlers for the app-lifecycle rustInvoke channels `app_exit`, `app_relaunch`, `app_hide`,
//! `main_window_raise` and `main_window_hide` (Phase 71 D-07).

use super::*;

/// The D-06 relaunch-vs-quit latch (Phase 98, 98-05, T-98-13): set while a relaunch is in flight, so an app exit asked for in the same
/// breath is dropped instead of turning the restart into a quit. The sidecar's `appState` held this latch while the sidecar owned
/// `relaunchApp`; the native `relaunchApp` sets this one. It is not reset on the success path (a relaunch is terminal for the
/// process) but IS cleared when the relaunch fails: the process then survives, and holding the latch would leave the app unquittable.
pub(crate) struct RelaunchLatch(AtomicBool);

impl RelaunchLatch {
    pub(crate) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// A relaunch is now in flight.
    pub(crate) fn begin(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// The relaunch did not happen.
    pub(crate) fn clear(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    pub(crate) fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

static RELAUNCH_IN_FLIGHT: RelaunchLatch = RelaunchLatch::new();

/// The process-wide relaunch latch `rpc_app_exit` checks.
pub(crate) fn relaunch_latch() -> &'static RelaunchLatch {
    &RELAUNCH_IN_FLIGHT
}

/// Whether an app exit must be dropped because `latch` says a relaunch is in flight.
pub(crate) fn exit_suppressed(latch: &RelaunchLatch) -> bool {
    latch.is_set()
}

/// Whether GameLib itself hid the main window for a game launch (Phase 98, 98-06; the TS `appState`'s `mainWindowHiddenByGameLib`, which
/// never saw the hides the Rust launch path made). Set by [`rpc_main_window_hide`] for every caller, cleared by
/// [`rpc_main_window_raise`] (a raise shows the window again). A window the user hid (tray, start in tray) never sets it, so an in-app
/// dialog never forces it back: the TS rule `raiseMainWindowForInAppDialog` held, now one rule in Rust (`in_app_dialog`).
pub(crate) struct HiddenByGameLib(AtomicBool);

impl HiddenByGameLib {
    pub(crate) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// GameLib has hidden the window.
    pub(crate) fn mark_hidden(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// The window is shown again.
    pub(crate) fn clear(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    pub(crate) fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

static MAIN_WINDOW_HIDDEN_BY_GAMELIB: HiddenByGameLib = HiddenByGameLib::new();

/// The process-wide flag [`rpc_main_window_hide`] sets and [`rpc_main_window_raise`] clears.
pub(crate) fn hidden_by_gamelib() -> &'static HiddenByGameLib {
    &MAIN_WINDOW_HIDDEN_BY_GAMELIB
}

/// The body of [`rpc_main_window_hide`] over `flag` and the host's `hide`: the flag is set only when the hide worked (a window that is
/// still showing was not hidden by GameLib).
fn hide_main_window_over<H>(flag: &HiddenByGameLib, hide: H) -> Result<Value, String>
where
    H: FnOnce() -> Result<(), String>,
{
    hide()?;
    flag.mark_hidden();
    Ok(Value::Null)
}

/// The body of [`rpc_main_window_raise`] over `flag` and the host's `raise`: the flag is cleared before the raise, so a raise that fails
/// (no main window) still leaves nothing marked hidden.
fn raise_main_window_over<R>(flag: &HiddenByGameLib, raise: R) -> Result<Value, String>
where
    R: FnOnce() -> Result<(), String>,
{
    flag.clear();
    raise()?;
    Ok(Value::Null)
}

// Exit the real Tauri process (Phase 33 Plan 04, D-05 app lifecycle essentials) via
// `AppHandle::exit()`. Backs `platform/index.ts`'s `app.exit()`/`app.quit()`. Only two
// sidecar-reachable call sites invoke this (`resetHeroic()`, the uninstall/quit exit
// path) -- both deliberate user/exit actions (T-33-12, accepted DoS disposition).
pub(crate) fn rpc_app_exit(app: &AppHandle) -> Result<Value, String> {
    // D-06 (98-05): a relaunch in flight owns this process's teardown; an exit now would turn the restart into a quit.
    if exit_suppressed(relaunch_latch()) {
        shell_eprintln!("[shell] app_exit: suppressed -- a relaunch is already in flight");
        return Ok(Value::Null);
    }
    if let Some(state) = app.try_state::<Arc<SidecarState>>() {
        state.begin_shutdown();
    }
    app.exit(0);
    Ok(Value::Null)
}

// Restart the real Tauri process (Phase 33 Plan 04, D-05 app lifecycle essentials) via
// `AppHandle::restart()`. Backs `platform/index.ts`'s `app.relaunch()`. `restart()` never
// returns (`-> !`) -- it either restarts the process directly (main thread) or blocks
// this spawned worker thread until the process exits (background thread), which is safe
// since the whole process is about to go away regardless.
//
// Phase 34.3 Plan 03 D-05 / REQ-34.3-06 (RESOLVED, no code change needed): dispatch_rust_channel
// always runs on a thread::spawn'd worker thread (see start_reader above), never the main
// thread, so this app.restart() call is always restart()'s BACKGROUND-THREAD branch -- it sets
// restart_on_exit=true and requests exit through the real event loop, rather than the
// main-thread branch that skips RunEvent::Exit entirely. That exit request fires
// tauri::RunEvent::Exit, and this file's own .run(...) closure (below main()) calls
// state.shutdown_child() on exactly that event -- BEFORE the process re-execs. Therefore there
// is no orphan-sidecar window for this codebase's calling pattern, and no extra
// state.shutdown_child() call belongs here -- adding one would be dead code inviting the next
// reader to wonder why it is duplicated. Verified against tauri 2.11.5's vendored source (the
// exact version this crate's Cargo.lock pins) by direct read of app.rs's restart()/run()/
// make_run_event_loop_callback() -- see 34.3-RESEARCH.md Q1 for the full evidence chain.
// restart()'s "skip the events" branch applies ONLY when restart() is called on the main
// thread, which this call site never is.
// Empirical confirmation is REQ-34.3-11's live-gate item 4 (a PACKAGED build: resetHeroic
// leaves exactly ONE sidecar process), not a Rust unit test -- a #[cfg(test)] test structurally
// cannot drive a live winit/tao event loop. One residual not traced here: the exact delivery
// guarantee of runtime_handle.request_exit(...) inside tauri-runtime-wry -- the same mechanism
// every existing app.exit() call in this codebase already depends on; the live-gate item above
// is where that residual closes empirically.
pub(crate) fn rpc_app_relaunch(app: &AppHandle) -> Result<Value, String> {
    if let Some(state) = app.try_state::<Arc<SidecarState>>() {
        state.begin_shutdown();
    }
    app.restart();
}

// Hide the real Tauri application (quick/260815-vvz) via `AppHandle::hide()`. Backs
// `platform/index.ts`'s `app.hide()`, whose one reachable caller is
// `raiseFrontmostBottledProcess`'s (`bottle.ts`) ~18s-miss yield fallback for bottled
// Steam install/uninstall -- when no matching installer/uninstaller window can be
// raised within that window, GameLib steps aside instead of staying in front of an
// invisible Steam confirm dialog (the root cause `steam-bottle-uninstall-reverts.md`
// records).
//
// `AppHandle::hide()` (tauri 2.11.5, `src/app.rs:1095-1104`) only exists
// `#[cfg(target_os = "macos")]` -- exact parity with real Electron's own `app.hide()`,
// which is macOS-only there too. An ungated call would not compile off macOS, so the
// two branches are `#[cfg]`-split; the non-macOS branch is a loud `eprintln!` declaring
// the no-op (never a silent lie), converging on the same `Ok(Value::Null)`.
//
// Thread-safety: `dispatch_rust_channel` always runs on a `thread::spawn`'d worker
// thread (see `clipboard_read_text`'s comment above and `start_reader`), never the
// main/reader thread -- so `AppHandle::hide()` always takes its
// `RuntimeOrDispatch::RuntimeHandle(h) => h.hide()?` branch, which posts to the real
// event loop rather than calling the runtime directly. Same mechanism the already-
// shipped `app_exit`/`app_relaunch` arms above rely on.
#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
pub(crate) fn rpc_app_hide(app: &AppHandle) -> Result<Value, String> {
    #[cfg(target_os = "macos")]
    {
        app.hide().map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        shell_eprintln!(
            "[dispatch_rust_channel] app_hide: declared no-op off macOS -- \
             AppHandle::hide() does not exist on this platform, exact parity with real \
             Electron's own macOS-only app.hide()"
        );
    }
    Ok(Value::Null)
}

// Bring the main window to the front before a bridge-notice dialog. Same three calls as
// the tray About arm (`open_about_window_from_tray`); takes no args, so there is no
// injection surface. A missing window is reported, not fatal. Bridge-notice
// dialogs call this through `rpc_main_window_raise`.
pub(crate) fn rpc_main_window_raise(app: &AppHandle) -> Result<Value, String> {
    raise_main_window_over(hidden_by_gamelib(), || {
        let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
            return Err("main_window_raise:no-main-window".to_string());
        };
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        // AppKit ignores this when GameLib is already active, so it only bounces the Dock icon when activation was declined with a game frontmost.
        #[cfg(target_os = "macos")]
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Critical));
        Ok(())
    })
}

// Hide GameLib for a game launch (quick 261108-kpc). Takes no args, so there is no
// injection surface. On macOS this is `AppHandle::hide()` (Cmd+H semantics), NOT
// `window.hide()`: there is no `RunEvent::Reopen` handler, so a hidden NSWindow could not
// be restored from the Dock, whereas a hidden app is unhidden natively by a Dock click,
// activation or `set_focus`. Elsewhere the main window is hidden and restored by the tray
// Show item or by relaunching (the focus sentinel shows + focuses it). Same worker-thread
// reasoning as the `AppHide` arm above.
pub(crate) fn rpc_main_window_hide(app: &AppHandle) -> Result<Value, String> {
    hide_main_window_over(hidden_by_gamelib(), || {
        #[cfg(target_os = "macos")]
        {
            app.hide().map_err(|e| e.to_string())?;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) else {
                return Err("main_window_hide:no-main-window".to_string());
            };
            let _ = window.hide();
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latch_starts_clear_sets_on_begin_and_clears_on_a_failed_relaunch() {
        let latch = RelaunchLatch::new();
        assert!(!latch.is_set());
        assert!(!exit_suppressed(&latch));
        latch.begin();
        assert!(latch.is_set());
        assert!(exit_suppressed(&latch));
        // A relaunch that returns an error leaves the process alive, so the latch is released.
        latch.clear();
        assert!(!exit_suppressed(&latch));
    }

    #[test]
    fn the_process_latch_is_clear_until_a_relaunch_starts() {
        assert!(!exit_suppressed(relaunch_latch()));
    }

    /// `rpc_app_exit` needs an `AppHandle`, so the guard is pinned in the source: the latch is read before the sidecar is told to begin
    /// its shutdown and before the app is asked to exit.
    #[test]
    fn rpc_app_exit_reads_the_latch_before_it_begins_the_shutdown_or_exits() {
        let source = include_str!("app_lifecycle.rs");
        let body_start = source
            .find("pub(crate) fn rpc_app_exit(")
            .expect("rpc_app_exit is in this file");
        let body = &source[body_start..];
        let guard = body
            .find("exit_suppressed(relaunch_latch())")
            .expect("the guard");
        let shutdown = body.find("begin_shutdown()").expect("begin_shutdown");
        let exit = body.find(&["app.exit", "(0)"].concat()).expect("the exit");
        assert!(
            guard < shutdown && shutdown < exit,
            "{guard} {shutdown} {exit}"
        );
    }

    #[test]
    fn a_hide_that_worked_marks_the_window_hidden_by_gamelib_and_a_raise_clears_it() {
        let flag = HiddenByGameLib::new();
        assert!(!flag.is_set());
        assert_eq!(hide_main_window_over(&flag, || Ok(())), Ok(Value::Null));
        assert!(flag.is_set());
        assert_eq!(raise_main_window_over(&flag, || Ok(())), Ok(Value::Null));
        assert!(!flag.is_set());
    }

    #[test]
    fn a_hide_that_failed_leaves_the_flag_clear() {
        let flag = HiddenByGameLib::new();
        let err = hide_main_window_over(&flag, || Err("main_window_hide:no-main-window".into()))
            .unwrap_err();
        assert_eq!(err, "main_window_hide:no-main-window");
        assert!(!flag.is_set());
    }

    #[test]
    fn a_raise_clears_the_flag_even_when_there_is_no_main_window_to_raise() {
        let flag = HiddenByGameLib::new();
        flag.mark_hidden();
        let err = raise_main_window_over(&flag, || Err("main_window_raise:no-main-window".into()))
            .unwrap_err();
        assert_eq!(err, "main_window_raise:no-main-window");
        assert!(!flag.is_set());
    }

    /// The real `rpc_main_window_hide` and `rpc_main_window_raise` need an `AppHandle`, so each is pinned to go through its helper over
    /// the process flag: every caller, the renderer's and the Rust launch path's, moves the same flag.
    #[test]
    fn the_real_hide_and_raise_move_the_process_flag() {
        let source = include_str!("app_lifecycle.rs");
        for (name, helper) in [
            (
                "pub(crate) fn rpc_main_window_hide(",
                "hide_main_window_over(hidden_by_gamelib()",
            ),
            (
                "pub(crate) fn rpc_main_window_raise(",
                "raise_main_window_over(hidden_by_gamelib()",
            ),
        ] {
            let start = source.find(name).expect(name);
            let body = &source[start..];
            let end = body.find("\n}\n").expect("the end of the function");
            assert!(body[..end].contains(helper), "{name}");
        }
    }
}
