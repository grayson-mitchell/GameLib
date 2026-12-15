//! The Amazon library's frame feed for the sidecar's read-only mirror. The state is declared here so the context holds
//! it from the start; the frame writer arrives with 92.2-14.

use std::sync::atomic::AtomicU64;

/// The mirror's state, shared by every clone of the [`crate::ctx::NileCtx`].
#[derive(Debug, Default)]
pub struct MirrorState {
    /// How many library writes this boot has made; a frame's revision.
    pub rev: AtomicU64,
}
