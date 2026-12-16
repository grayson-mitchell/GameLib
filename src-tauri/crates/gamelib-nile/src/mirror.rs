//! The Amazon library's frame feed for the sidecar's read-only mirror. Every library write ends in [`commit`], which moves
//! the revision (`rev`) when the write changed anything. The frame writer is this module's own task (92.2-17 task 3).

use std::sync::atomic::{AtomicU64, Ordering};

use crate::ctx::NileCtx;
use crate::library::Change;

/// The mirror's state, shared by every clone of the [`crate::ctx::NileCtx`].
#[derive(Debug, Default)]
pub struct MirrorState {
    /// How many library writes this boot has made; a frame's revision.
    pub rev: AtomicU64,
}

/// A library write is done: `change` is what it moved. A write that moved nothing moves nothing.
pub(crate) fn commit(ctx: &NileCtx, change: Change) {
    if change.is_empty() {
        return;
    }
    ctx.mirror().rev.fetch_add(1, Ordering::SeqCst);
}
