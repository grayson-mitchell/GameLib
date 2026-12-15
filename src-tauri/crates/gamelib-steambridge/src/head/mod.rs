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
