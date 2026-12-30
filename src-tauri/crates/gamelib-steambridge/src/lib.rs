//! Tauri-free Steam bridge install (Phase 95, STM-03).
//!
//! The bridge runs a Windows Steam game in a per-game CrossOver bottle with GameLib's own `steam_api`
//! shim. Phases 95 to 97 move that path from TypeScript into this crate, and Phase 96 also moves the bridge's
//! native helper here ([`helper`]). 95-01 is the tracer: the `.bridge`
//! verdict schema ([`verdict`]) moved here out of `gamelib-steamlaunch`, and one op,
//! `steambridge_resolve_launch_exe` ([`launch_exe`]), runs end to end from a TS shim through the shell's
//! `steambridge_dispatch` into [`ops::dispatch`].
//!
//! Layering. This crate sits above `gamelib-steaminstall`, `gamelib-steamlib` and `gamelib-store`.
//! `gamelib-steamlaunch` depends on it (it reads the verdict schema from here); this crate depends on
//! nothing that depends on `gamelib-steamlaunch`, and never on the launch crate itself. It never calls TS
//! (D-03).
//!
//! The sync-entry rule, as in `gamelib-steaminstall`: every op is synchronous and runs on the shell's
//! rustInvoke worker thread.
//!
//! Secret hygiene (T-28-04): no op logs an argument, a path or a record. Errors carry fixed codes.

// Under `cfg(test)` the crate names itself, so a recording module shared with the integration tests (which reach
// the crate as `gamelib_steambridge::`) compiles unchanged inside the unit tests (96-04, `helper::test_ports`).
#[cfg(test)]
extern crate self as gamelib_steambridge;

mod app_id;
/// Copies the save folders Steam syncs itself between Mac Steam and the bottle (quick 261231-ia7).
pub mod auto_cloud;
/// The per-game bridge bottle's lifecycle: the guard chain and the one session end (Phase 96.1, STM-04).
pub mod bottle;
/// Bottled Steam in Rust: the narrow CEG-only fallback of D-04, over the 96.2 session machinery (Phase 96.3, STM-04).
pub mod bottled;
/// The bridge's one clone core: the DRM and overlay policies over a clone of the installed CrossOver, built dark behind
/// goldens (Phase 97.1, D-07). Its first parts are the ntdll patch table (the CrossOver allowlist, D-08) and the patch.
pub mod clone;
/// Shim coverage and interface-version resolution (95-07), over the generated tables.
pub mod coverage;
/// The DRM mode in Rust, built dark behind goldens (Phase 97.1, D-13): its first submodule is the trace grammar the census
/// reads (97.1-02).
pub mod drm;
/// The DRM stamp on a placement result: SteamStub wrapper, CEG markers and the effective arch (95-10).
pub mod drm_stamp;
/// The bridge ops' one per-app flight table (95.3-06).
pub mod flight;
/// The Rust bridge launch head, built dark behind goldens (Phase 97, D-13): its first submodule is the wine-log path rules.
pub mod head;
/// The native bridge helper: spawn, readiness, the other-session guard and the per-app registry (Phase 96, D-02).
pub mod helper;
/// The bridge install op (95.2): the install-root and bridge-mode derivations, the seams, the flow and the owed finish.
pub mod install;
/// Resolves a bridge title's Windows launch executable (95-01: the stored-target arm).
pub mod launch_exe;
/// The update, verify and uninstall ops' own context slot and ports (95.3-05).
pub mod maintenance;
/// The op dispatcher: one entry per `steambridge_*` rustInvoke channel.
pub mod ops;
/// The bridge drivers in Rust (Phase 98.3): the install order the TypeScript driver ran, over ports.
pub mod orchestrate;
/// The original-file rules: the shim marker test, the `.gamelib-orig` backup, fingerprints, probe and
/// restore (95-08).
pub mod originals;
/// The Phase 60 Shift+Tab overlay in Rust, built dark behind goldens (Phase 97.2, D-13): the policy, paths, notice lines
/// and `CX_ENV` values, the attach watch, the TCP preparation over the clone core with its production ports, and the head's
/// overlay seam. The session reactions that use it are [`session::reactions`].
pub mod overlay;
/// Shim placement: the guards, the import scan, the coverage verdict, the withhold rules and the copy (95-10).
pub mod place;
/// The seams the crate fills against and the context that bundles them.
pub mod ports;
/// The production port implementations (no Tauri).
pub mod prod;
/// The shared-redistributable runner's context, ports and slot (95.1-03).
pub mod redist;
/// The bridged launch session: its registry, generations and runtime (Phase 96.2, STM-04).
pub mod session;
/// The one async single-flight table of the clone core and the DRM mode (WR-06).
mod shared_flight;
/// The generated shim export and served-version tables (`meta/gen_vtables.ts`, 95-07).
pub mod shim_tables;
/// The `.bridge` verdict record's shape and zod rules.
pub mod verdict;
/// The install-tree walks: containment, the runtime-loaded, Unreal, importer and managed scans (95-08).
pub mod walk;

use std::sync::{Arc, RwLock};

use crate::ports::BridgeCtx;

static SLOT: RwLock<Option<Arc<BridgeCtx>>> = RwLock::new(None);

/// Installs the process's one context. Installing does no I/O. `false` when one is already installed
/// (the first stays). Before this ran, every op answers [`ops::NOT_READY`].
pub fn install(ctx: Arc<BridgeCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<BridgeCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<BridgeCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}
