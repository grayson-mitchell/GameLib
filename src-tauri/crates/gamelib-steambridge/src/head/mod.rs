//! The Rust bridge launch head (Phase 97).
//!
//! The head is what prepares a bridged Play before the session [`launch`](crate::session::launch) op runs: the arm
//! decisions, the wine command's settings and the per-arm files. It is built dark here, behind goldens recorded from the
//! TypeScript head (D-13): `head::run` landed in 97-10, and nothing calls any of this live until the 97.3 cutover. Until
//! then the TypeScript head supplies the launch op's input and the op checks it (D-11).
//!
//! Submodules:
//! - [`wine_log`] (97-05): the DRM and overlay wine-log paths Rust builds itself, confined to the GameLib trace roots.
//! - [`ports`] (97-07): the head's effect ports (`KnownFixPorts` so far; 97-08 to 97-10 add theirs) and [`prod`] their
//!   production fills.
//! - [`known_fixes`] (97-07): the per-game known-fix applier: tier-1 env, winetricks verbs and `runInPrefix`, the tier-2
//!   registry and dllOverrides, the GStreamer overlays, the GameMaker default, the shim cfg lines, the launch command
//!   parts, the DLL-override table and the per-game env.
//! - [`notices`] (97-08): every notice the head sends, its copy and the order of its side effects, held to the
//!   `notices` goldens.
//! - [`connectivity`] (97-08): the fresh, bounded, fail-open offline check a Play runs (`connectivityNow.ts`), held to
//!   its TypeScript unit test case for case.
//! - [`engine`] (97-09): TCP engine selection (`selectLaunchEngine`): the offline refusal, the decision, the built-in
//!   engine download, the selection check, the bottle prepare with its refusal arms, the record and the toast, held to
//!   the `launch_head` engine cases.
//! - [`run`] (97-10): `head::run`, the launch head itself, from the in-flight gate through the arms to the launch op, with
//!   [`input`] building the op's input. D-13: built dark, nothing calls it before the 97.3 cutover. D-14: no update gate
//!   here; the pre-launch update gate stays a TypeScript pre-step the 98 router runs before `steamlaunch_play`. The DRM arm
//!   hands the preparation to the two-phase [`ports::DrmSeam`] (97.1-10: `prepare` answers a [`ports::DrmReady`], the head's one
//!   fire step starts it) and the TCP arm's overlay is the [`ports::OverlaySeam`] (97.2).
//! - [`settings`] (97-09): the bridge bottle settings composition (`getBridgeBottleSettings`) and the per-app
//!   `RunnerRegistry` 97.1 (the DRM runner) and 97.2 (the overlay runner) insert their entries into.

pub mod connectivity;
pub mod engine;
pub mod input;
pub mod known_fixes;
pub mod notices;
pub mod ports;
pub mod prod;
pub mod run;
pub mod settings;
pub mod steam_links;
pub mod wine_log;

use std::sync::{Arc, RwLock};

use run::HeadCtx;

/// The word for a call before the shell installed the head's context.
pub const NOT_READY: &str = crate::ops::NOT_READY;
/// The word for a call once the quit began.
pub const SHUTTING_DOWN: &str = crate::ops::SHUTTING_DOWN;
/// The word for a call made from inside a tokio runtime: the caller waits on a channel, so a runtime thread would block.
pub const WRONG_THREAD: &str = "steambridge:wrong-thread";
/// The word for a head run whose task ended without an answer (a panic, or the runtime dropped).
pub const HEAD_DROPPED: &str = "steambridge:head-dropped";

static HEAD: RwLock<Option<Arc<HeadCtx>>> = RwLock::new(None);

/// Installs the process's one head context (97.3-06). Installing does no I/O and builds no runtime. `false` when one is
/// already installed (the first stays).
pub fn install(ctx: Arc<HeadCtx>) -> bool {
    let mut slot = HEAD.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed head context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<HeadCtx>> {
    HEAD.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether a head run is in flight for `app_id`: from the moment the installed head admitted the Play until the run settled,
/// which starts long before the launch op begins a session (97.3 review CR-61). `false` before the head is installed.
pub fn launching(app_id: &str) -> bool {
    current().is_some_and(|ctx| ctx.in_flight.contains(app_id))
}

/// The runner registered for `app_id` in the installed head's registry (a DRM or overlay clone), `None` before the head
/// is installed or when the app has none. The redist pass reads it so its session end stops the runner's wineserver and
/// the pass runs under the runner's bottle settings (97.3-11, T-97.1-47).
pub fn runner_for(app_id: &str) -> Option<settings::RunnerEntry> {
    current().and_then(|ctx| runner_for_with(&ctx, app_id))
}

/// [`runner_for`] over an explicit head context (a test's own).
pub fn runner_for_with(ctx: &HeadCtx, app_id: &str) -> Option<settings::RunnerEntry> {
    ctx.runners.get(app_id)
}

/// The composed bridge bottle settings of `app_id` over the installed head, with whether a runner or engine is live for
/// it (97.3-12): the runner registered since 97.3-08, then the registered non-CrossOver engine, then stock CrossOver.
/// `Err` is [`NOT_READY`] before the head is installed, else the read's fixed word (a non-Steam app id, or settings with no
/// wine to run).
pub fn bridge_settings_for(app_id: &str) -> Result<(bool, serde_json::Value), String> {
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    bridge_settings_with(&ctx, app_id)
}

/// [`bridge_settings_for`] over an explicit head context (a test's own).
pub fn bridge_settings_with(
    ctx: &HeadCtx,
    app_id: &str,
) -> Result<(bool, serde_json::Value), String> {
    settings::composed_bridge_settings(&*ctx.settings, &ctx.runners, app_id).map_err(str::to_string)
}

/// `bridgeBottleFacts` for `app_id` over `ctx`: the protected names, the registered runner's wineserver directory, the
/// registered engine's wineserver and the wine-bin hints, all read from Rust state (97.3-11). `Err` is the read's own word.
pub fn bottle_facts_with(
    ctx: &HeadCtx,
    app_id: &str,
) -> Result<crate::bottle::BottleFacts, String> {
    ctx.ops.bottle_facts(app_id)
}
