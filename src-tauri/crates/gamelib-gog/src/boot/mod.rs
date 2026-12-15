//! The `boot` op slice: the boot-time library and state initialisation ops (92-20, over [`init`] and [`mac_arch`]). In 92 every op
//! here is CLI-only (D-20): a name goes in `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.

use serde_json::{json, Value};

use gamelib_launch::runner::call_runner::RunnerHost;

use crate::ctx::GogCtx;
use crate::{decode, OpSlice, RouteFuture};

pub mod init;
pub mod mac_arch;

pub use init::{
    init, init_bounded, reconcile_user, redist_check, restore_manifests, run_bounded, when_online,
    InitOutcome, WhenOnline, BOOT_INIT_TIMEOUT,
};
pub use mac_arch::{MacArchProbe, MacArchVerdict};

pub const SLICE: OpSlice = OpSlice {
    module: "boot",
    ops: &[],
    cli_only_ops: &["gog_boot_init", "gog_boot_when_online"],
    runner_host_ops: &["gog_boot_init", "gog_boot_when_online"],
    route,
};

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `GOGLibraryManager.init`: `[host]`. The boot op, bounded by the token and `BOOT_INIT_TIMEOUT`, with no Mac arch probe
            // (the CLI has none). Answers `{ completed, online, onlineLegs, manifestsRestored, redistQueue, macArchCandidates,
            // macArchApplied }`; `completed` is false when the op was cut short.
            "gog_boot_init" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                match run_bounded(ctx, &host, None, BOOT_INIT_TIMEOUT).await {
                    Some(outcome) => Ok(outcome.to_value()),
                    None => Ok(InitOutcome::incomplete_value(ctx.launch.engine.is_online())),
                }
            }
            // The online legs of the boot (the manifests restore, the redist check, the user reconcile): `[host]`. Answers
            // `{ manifestsRestored, redistQueue }`.
            "gog_boot_when_online" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let found = when_online(ctx, &host).await;
                Ok(json!({
                    "manifestsRestored": found.manifests_restored,
                    "redistQueue": found.redist_queue.unwrap_or(Value::Null),
                }))
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
