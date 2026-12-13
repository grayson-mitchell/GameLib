//! The Rust bridge launch head (Phase 97).
//!
//! The head is what prepares a bridged Play before the session [`launch`](crate::session::launch) op runs: the arm
//! decisions, the wine command's settings and the per-arm files. It is built dark here, behind goldens recorded from the
//! TypeScript head (D-13): `head::run` lands in 97-10, and nothing calls any of this live until the 97.3 cutover. Until
//! then the TypeScript head supplies the launch op's input and the op checks it (D-11).
//!
//! Submodules:
//! - [`wine_log`] (97-05): the DRM and overlay wine-log paths Rust builds itself, confined to the GameLib trace roots.

pub mod wine_log;
