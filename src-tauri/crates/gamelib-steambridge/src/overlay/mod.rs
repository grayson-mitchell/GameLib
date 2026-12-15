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
//! - [`notice`] (97.2-01): the six setup steps, their fail-open notice lines and the step text;
//! - [`tokens`] (97.2-01): the `CX_ENV` tokens, the env values and the env merge, and the one `CX_ENV` merge the DRM launch
//!   environment shares;
//! - [`input_fix`] (97.2-01): the dev input probe and the release experiment, armed only by two named variables whose
//!   values the caller hands in;
//! - [`inputs`] (97.2-02): the check that Mac Steam's two dylibs and the overlay shim are regular files, with the stat
//!   (Steam) and lstat (shim) split;
//! - [`wine_log`] (97.2-02): the overlay wine log's trace root (`0700`, a real directory), its keep-eight retention and the
//!   new log's path. The file itself is created by the launch op's `O_NOFOLLOW` open;
//! - [`attach_watch`] (97.2-03): the diagnostic that reads Mac Steam's `console_log.txt` for the `GameOverlay: started` line
//!   after a launch, a bounded, registered, cancellable task;
//! - [`steps`] (97.2-04): the preparation's two ports, [`steps::OverlaySteps`] (the policy's reads, the CrossOver locator,
//!   the settings read and the wineserver end) and [`steps::OverlayStatePort`] (the two engine pushes), and (97.2-05) their
//!   production fills [`steps::ProdOverlaySteps`] and [`steps::ProdOverlayStatePort`];
//! - [`prepare`] (97.2-04): the TCP preparation, [`prepare::prepare_tcp`], with the input fix and the probe
//!   ([`input_fix`]) and the setup-failure notice ([`notice::notify_overlay_setup_failed`]);
//! - [`seam`] (97.2-05): the head's [`OverlaySeam`](crate::head::ports::OverlaySeam), [`seam::ProdOverlaySeam`], which maps
//!   the head's request onto [`prepare::prepare_tcp`] and ports the fire step's overlay merge.

pub mod attach_watch;
pub mod input_fix;
pub mod inputs;
pub mod notice;
pub mod paths;
pub mod policy;
pub mod prepare;
pub mod seam;
pub mod steps;
pub mod tokens;
pub mod wine_log;
