//! The process's one [`InstallCtx`] (90.1-19, SC2).
//!
//! The shell builds the context once at boot over its production ports and installs it here; every
//! `steaminstall_*` op then runs against [`current`]. Installing does no I/O: the ports open their stores,
//! directories and helpers on first use. Before [`install`] ran, the op dispatcher answers
//! `steaminstall:not-ready` (`ops.rs`), never a TypeScript fallback.
//!
//! A test installs its own context with [`install_for_test`] and empties the slot with
//! [`reset_for_test`]; tests that touch the slot take turns (it is process-wide).

use std::sync::{Arc, RwLock};

use crate::ports::InstallCtx;

static SLOT: RwLock<Option<Arc<InstallCtx>>> = RwLock::new(None);

/// Installs the process's one context. `false` when one is already installed (the first stays).
pub fn install(ctx: Arc<InstallCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<InstallCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<InstallCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}
