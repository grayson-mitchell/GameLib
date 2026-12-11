//! The library mirror: the frame queue behind the library's writes. Filled by 92-18; empty until then. Part of the layout 92-03 fixed so later plans add code without
//! editing `lib.rs`, `ctx.rs` or `Cargo.toml`.

/// The library mirror's state, shared by every clone of the [`crate::ctx::GogCtx`]. 92-18 adds its fields.
#[derive(Debug, Default)]
pub struct MirrorState {}
