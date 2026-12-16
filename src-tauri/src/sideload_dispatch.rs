//! The shell's side of the sideloaded-game services (Phase 92.3, STO-03, D-17, D-20, D-21): the one [`SideloadCtx`], its real
//! ports ([`ShellSideloadPorts`]) and the `rustInvoke` arms over the Tauri-free `gamelib-sideload` crate. The sideload twin of
//! `nile_dispatch.rs`.
//!
//! The ops here sit behind cross-runner channels, so they stay sidecar-reached (D-20, D-21): the 92.3 thin router calls them through
//! `requestRustInvoke` and no native channel is registered in this file. The renderer never reaches them.
//!
//! One `Arc<SideloadCtx>` is built in `run_setup` right after the Amazon context, over that same `Arc<LaunchCtx>`: a runner call
//! shares the launch context's abort table and shutdown token. Building it spawns nothing and waits on nothing. An op before
//! [`install`] answers `<op>:not-ready`.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`) and, per call, the launcher's process facts
//! ([`launch_hosts`]: the runner host, the prepare host and the tools host), which the sidecar must not send (T-88.1-14, T-88.1-26).
//! `sideload_stop` runs through [`gamelib_sideload::dispatch_sync_with_steps`] over the launcher steps built from those facts, not
//! the plain dispatch (whose default hosts hold an empty process environment, enough for the tracked kill but not for the
//! `wineboot -k` fallback).
//!
//! T-92.3-17 (T-28-04 / T-91-43): nothing here formats an argument, a path, an executable or an app name into a log line or an error.
//! A rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate decodes the arguments
//! strictly again.

use super::*;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_sideload::ctx::{Platform, SideloadCtx};
use gamelib_sideload::launch::{GamelibLaunchSteps, LaunchHosts};

use crate::ipc_contract::SideloadStopArgs;

/// The one context, set once by [`install`].
static SIDELOAD_CTX: OnceLock<Arc<SideloadCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn sideload_ctx() -> Option<&'static Arc<SideloadCtx>> {
    SIDELOAD_CTX.get()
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

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing here spawns,
/// connects or waits.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> SideloadCtx {
    SideloadCtx::new(launch, platform).with_ports(Arc::new(ShellSideloadPorts))
}

/// Builds the one context and stores it. Called from `run_setup` after the Amazon context; without a launch context there is
/// nothing to build over and every sideload channel keeps answering not-ready. A second call is ignored (the first context
/// stays). Spawns nothing and waits on nothing.
pub(crate) fn install(_app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    // A second call keeps the first context.
    drop(SIDELOAD_CTX.set(Arc::new(build_ctx(Arc::clone(launch), platform()))));
}

/// What the shell hands the sideload crate's ports: the shortcut writes, the Steam shortcut, the recent-games list and the
/// guarded removal, each through the dispatcher that already owns it (filled by 92.3-06 task 2; until then the crate's defaults).
pub(crate) struct ShellSideloadPorts;

impl gamelib_sideload::ctx::SideloadPorts for ShellSideloadPorts {}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no generated
/// decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "sideload_stop" => SideloadStopArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the sidecar. The generated decode reads the leading values and ignores a surplus, so a
/// call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "sideload_stop" => 1,
        _ => 0,
    }
}

/// The launcher's process facts, read from this process and never taken from the sidecar: the environment a child inherits and the
/// `PATH`, the prepare step's host and the tool facts the wine finish step runs under. A fact that does not read back (it cannot:
/// the shell builds each as the crate's own shape, which the tests below hold) is left empty rather than failing a stop.
fn launch_hosts() -> LaunchHosts {
    LaunchHosts {
        runner: serde_json::from_value(launch_dispatch::runner_host()).unwrap_or_default(),
        prepare: serde_json::from_value(launch_dispatch::prepare_host()).unwrap_or_default(),
        tools: wine_dispatch::tools_host(),
    }
}

/// The body of the sideload arms over a given context and hosts: `op` is the op the arm names (a string literal the parity test
/// holds equal to the arm's own name), `args` are what the sidecar sent. The generated decode and the arity run first, so a bad
/// call is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the crate
/// over the launcher steps the shell builds from `hosts` (taken only once the context is there). These arms run on the
/// dispatcher's worker thread for this one request, never inside a runtime, so the crate's own synchronous entry drives the op.
pub(crate) fn rpc_sideload_op_over(
    ctx: Option<&Arc<SideloadCtx>>,
    op: &'static str,
    args: &[Value],
    hosts: impl FnOnce() -> LaunchHosts,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    let steps = GamelibLaunchSteps::new((**ctx).clone(), hosts());
    gamelib_sideload::dispatch_sync_with_steps(op, args, ctx, &steps)
}

/// The sideload `rustInvoke` arms: one shared body for every op the 92.3 router calls, each arm of the router naming its own op.
pub(crate) fn rpc_sideload_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_sideload_op_over(sideload_ctx(), op, args, launch_hosts)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use gamelib_testutil::FakeHome;
    use serde_json::json;

    use crate::legendary_dispatch::tests::launch_over;

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<SideloadCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    /// `rpc_sideload_op_over` with hosts that must not be asked for (an op that is refused before the context).
    fn rpc_without_hosts(
        ctx: Option<&Arc<SideloadCtx>>,
        op: &'static str,
        args: &[Value],
    ) -> Result<Value, String> {
        rpc_sideload_op_over(ctx, op, args, || panic!("{op} asked for the hosts"))
    }

    #[test]
    fn sideload_dispatch_stop_is_not_ready_before_install() {
        assert_eq!(
            rpc_without_hosts(None, "sideload_stop", &[json!("a")]).unwrap_err(),
            "sideload_stop:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_sideload_op("sideload_stop", &[json!("a")]).unwrap_err(),
            "sideload_stop:not-ready"
        );
    }

    #[test]
    fn sideload_dispatch_stop_over_an_installed_context_reaches_the_crate_and_answers_null() {
        let home = FakeHome::new("sideload-shell-stop-");
        let ctx = bare_ctx(&home);
        // An app the library lacks has no executable: nothing is touched and the answer is `null` (delta
        // `sideload-stop-unknown-app-is-a-no-op`). The hosts are the shell's own, built once the context is there.
        let answer = rpc_sideload_op_over(Some(&ctx), "sideload_stop", &[json!("a")], || {
            LaunchHosts::default()
        });
        assert_eq!(answer, Ok(Value::Null));
    }

    #[test]
    fn sideload_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("sideload-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-stop-argument-92";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![],
                vec![json!(1)],
                vec![json!({ "x": secret })],
                vec![json!("a"), json!(secret)],
            ] {
                let err = rpc_without_hosts(ctx, "sideload_stop", &args).unwrap_err();
                assert_eq!(err, "sideload_stop:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_without_hosts(ctx, "sideload_not_an_arm", &[json!(secret)]).unwrap_err();
            assert_eq!(err, "sideload_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
    }

    #[test]
    fn sideload_dispatch_the_production_hosts_read_back_as_the_crates_own_shapes() {
        // `launch_hosts` falls back to an empty fact on a parse failure; this holds that the shell's own JSON never takes it.
        assert!(
            serde_json::from_value::<gamelib_launch::runner::call_runner::RunnerHost>(
                launch_dispatch::runner_host()
            )
            .is_ok()
        );
        assert!(
            serde_json::from_value::<gamelib_launch::prepare::launch::PrepareHost>(
                launch_dispatch::prepare_host()
            )
            .is_ok()
        );
        let hosts = launch_hosts();
        assert!(
            !hosts.runner.env.is_empty(),
            "the process environment is the runner's"
        );
    }
}
