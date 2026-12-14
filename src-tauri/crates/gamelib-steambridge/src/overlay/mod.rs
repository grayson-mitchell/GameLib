//! The Phase 60 Shift+Tab overlay in Rust (Phase 97.2), built dark until the 97.3 cutover (D-13): nothing in
//! `src-tauri/src` calls any of this yet.
//!
//! The overlay is fail-open: a step that cannot run reports a notice and the launch goes on without the overlay, while
//! the DRM component ([`crate::drm`]) stays fail-closed. The overlay runs on the TCP clone and on the DRM clone (D-05);
//! 97.2 builds both, 97.3 proves them live.
//!
//! The DRM boundary: nothing in this module starts `gameoverlayui` or edits a game exe. Every log line carries words,
//! appIds, pids and milliseconds only (T-28-04).
//!
//! Submodules:
//! - [`policy`] (97.2-01): whether the overlay is on for a title, and the abnormal-exit predicate;
//! - [`paths`] (97.2-01): the on-disk layout under `<appFolder>/steam-bridge/overlay/`;
//! - [`notice`] (97.2-01): the six setup steps, their fail-open notice lines and the step text.

pub mod notice;
pub mod paths;
pub mod policy;
