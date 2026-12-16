//! The shell's side of the Amazon services (Phase 92.3, STO-03, D-17, D-20, D-21): the one [`NileCtx`] and the `rustInvoke`
//! arms over the Tauri-free `gamelib-nile` crate. The nile twin of `gog_dispatch.rs`.
//!
//! The ops here sit behind cross-runner channels, so they stay sidecar-reached (D-20, D-21): the 92.3 thin router calls them
//! through `requestRustInvoke`, and no native channel is registered in this file. The renderer never reaches them. (The nile-only
//! channels, the sign-in pair among them, go native in 92.3-15.)
//!
//! The context holds the shell's real login window ([`humble_login::ShellLoginWindow`], installed by [`install`]). A unit test
//! builds a context without one ([`build_ctx`]), because a window needs an `AppHandle`.
//!
//! One `Arc<NileCtx>` is built in `run_setup` right after the GOG context, over that same `Arc<LaunchCtx>`: a runner call shares
//! the launch context's abort table and shutdown token, so the TS abort registry's forward to `launch_runner_abort` ends a Rust
//! nile run. Building it spawns nothing and waits on nothing. An op before [`install`] answers `<op>:not-ready`.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`), the app folder, user-data folder and tools
//! path (the launch context's engine paths, which are the ones `appPaths.ts` derives) and, per call, the runner host (the
//! environment a child inherits and the `PATH`, [`launch_dispatch::runner_host`]), which the sidecar must not send (T-88.1-14).
//!
//! T-92.3-01 (T-28-04 / T-91-43): nothing here formats an argument, a path, a token, an account name or an app name into a log
//! line or an error. A rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate
//! decodes the arguments strictly again.

use super::*;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};

use crate::ipc_contract::NileLibrarySnapshotArgs;

/// The one context, set once by [`install`].
static NILE_CTX: OnceLock<Arc<NileCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn nile_ctx() -> Option<&'static Arc<NileCtx>> {
    NILE_CTX.get()
}

/// The platform the crate is told about (it never asks the OS itself).
fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(target_os = "windows") {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing here
/// spawns, connects or waits. The paths are the launch context's engine paths (`appPaths.ts`'s `appFolder`, `userData` and
/// `toolsPath`), laid out as `deriveNilePaths` lays them out.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> NileCtx {
    let paths = NilePaths::derive(
        &launch.engine.paths.app_folder,
        &launch.engine.paths.user_data,
        &launch.engine.paths.tools_path,
    );
    NileCtx::new(launch, paths, platform)
}

/// Builds the one context and stores it. Called from `run_setup` after the GOG context; without a launch context there is nothing
/// to build over and every nile channel keeps answering not-ready. A second call is ignored (the first context stays). The
/// context carries the shell's login window: the sign-out's cookie step drives it, and without one that step is skipped and
/// says so. Spawns nothing and waits on nothing: the boot task ([`start_boot`]) is started by 92.3-12, in the commit that turns
/// the TypeScript nile boot off.
pub(crate) fn install(app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    let ctx = build_ctx(Arc::clone(launch), platform())
        .with_login_window(Arc::new(humble_login::ShellLoginWindow::new(app.clone())));
    // A second call keeps the first context.
    drop(NILE_CTX.set(Arc::new(ctx)));
}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no
/// generated decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "nile_library_snapshot" => NileLibrarySnapshotArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the sidecar (the host is the shell's, appended after). The generated decode reads the
/// leading values and ignores a surplus, so a call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        // `nile_library_snapshot` and anything else: none.
        _ => 0,
    }
}

/// The argument list the crate is handed for `op`, from what the sidecar sent: the runner host (the shell's own facts,
/// T-88.1-14) is appended after the sent arguments for the ops in the crate's `runner_host_ops`.
fn prepare_call(op: &str, args: &[Value], host: impl FnOnce() -> Value) -> Vec<Value> {
    let mut call = args.to_vec();
    if gamelib_nile::runner_host_ops().contains(&op) {
        call.push(host());
    }
    call
}

/// The body of the nile arms over a given context and host: `op` is the op the arm names (a string literal the parity test holds
/// equal to the arm's own name), `args` are what the sidecar sent. The generated decode and the arity run first, so a bad call
/// is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the crate over
/// [`prepare_call`]'s arguments. `host` is the shell's own facts, taken only once the context is there. These arms run on the
/// dispatcher's worker thread for this one request, never inside a runtime, so the crate's own `dispatch_sync` drives the op there.
pub(crate) fn rpc_nile_op_over(
    ctx: Option<&Arc<NileCtx>>,
    op: &'static str,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    let call = prepare_call(op, args, host);
    gamelib_nile::dispatch_sync(op, &call, ctx)
}

/// The nile `rustInvoke` arms: one shared body for every op the 92.3 router calls, each arm of the router naming its own op.
pub(crate) fn rpc_nile_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_nile_op_over(nile_ctx(), op, args, launch_dispatch::runner_host)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use gamelib_testutil::FakeHome;
    use serde_json::json;

    use crate::legendary_dispatch::tests::launch_over;

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<NileCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    #[test]
    fn nile_dispatch_library_snapshot_is_not_ready_before_install() {
        assert_eq!(
            rpc_nile_op_over(None, "nile_library_snapshot", &[], host).unwrap_err(),
            "nile_library_snapshot:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_nile_op("nile_library_snapshot", &[]).unwrap_err(),
            "nile_library_snapshot:not-ready"
        );
    }

    #[test]
    fn nile_dispatch_library_snapshot_answers_the_crates_snapshot_over_an_installed_context() {
        let home = FakeHome::new("nile-shell-snapshot-");
        let ctx = bare_ctx(&home);
        let answer = rpc_nile_op_over(Some(&ctx), "nile_library_snapshot", &[], || {
            panic!("nile_library_snapshot takes no runner host")
        })
        .unwrap();
        let mut keys: Vec<&str> = answer
            .as_object()
            .expect("the snapshot is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["entries", "installed", "rev"]);
        assert_eq!(answer, gamelib_nile::mirror::snapshot(&ctx).to_value());
    }

    #[test]
    fn nile_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("nile-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-snapshot-argument-31";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![json!(secret)],
                vec![json!({ "x": secret })],
                vec![json!(1), json!(secret)],
            ] {
                let err = rpc_nile_op_over(ctx, "nile_library_snapshot", &args, host).unwrap_err();
                assert_eq!(err, "nile_library_snapshot:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_nile_op_over(ctx, "nile_not_an_arm", &[json!(secret)], host).unwrap_err();
            assert_eq!(err, "nile_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
    }

    /// The call sites are pinned in the source: a test cannot start `run_setup`, and the install must follow the GOG one.
    #[test]
    fn nile_dispatch_run_setup_installs_the_context_after_the_gog_one() {
        let main = include_str!("main.rs");
        let gog = main
            .find("gog_dispatch::install(app.handle());")
            .expect("the GOG install");
        let nile = main
            .find("nile_dispatch::install(app.handle());")
            .expect("the nile install");
        assert!(gog < nile, "nile installs after gog");
    }

    #[test]
    fn nile_dispatch_install_builds_over_the_launch_context_and_logs_nothing() {
        let source = production_source();
        // Built over the launch context (the TS abort registry's forward ends the run through it): no launch context, no nile one.
        assert!(source.contains("launch_dispatch::launch_ctx()"));
        assert!(source.contains("Arc::clone(launch)"));
        assert!(source.contains("humble_login::ShellLoginWindow::new(app.clone())"));
        // T-92.3-01: no argument, path, token, account or app name is formatted into a log line or an answer.
        assert!(!source.contains("format!("));
        assert!(!source.contains("shell_log"));
        // The arm appends the shell's runner host, never one the sidecar sent.
        assert!(source.contains("launch_dispatch::runner_host"));
        assert!(source.contains("NileLibrarySnapshotArgs::from_args(args)"));
    }

    /// The production half of this file (the test module cut off).
    fn production_source() -> &'static str {
        let source = include_str!("nile_dispatch.rs");
        &source[..source.find("#[cfg(test)]").unwrap()]
    }
}
