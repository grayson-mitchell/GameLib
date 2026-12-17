//! GameLib's download manager (Phase 93, STO-04), Tauri-free.
//!
//! The crate owns the queue and the finished history. Persisted elements stay ordered
//! [`gamelib_store::json::Json`] from load to save, so a key this build does not know (one a newer
//! build or the old TypeScript wrote) survives a round trip in its place (D-13, FND-06). Everything
//! outside the crate (runners, the renderer, the shell, the clock) is reached through ports.

pub mod store;
