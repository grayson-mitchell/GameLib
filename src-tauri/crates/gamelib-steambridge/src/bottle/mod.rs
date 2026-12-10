//! The per-game bridge bottle's lifecycle, in Rust (Phase 96.1, STM-04).
//!
//! The TypeScript `bridgeBottleLifecycle.ts` stopped, provisioned, removed and ended the session of a
//! `GameLibSteamBridge-<appId>` bottle. This module is its Rust home, built up by 96.1's plans: the guard chain and the
//! one session end first (96.1-02), the rest on top of them.
//!
//! OD-1 (SC2 = same primitives): Stop and the end-of-session kill reuse the engine primitives the removal core uses.
//! There is one session end, [`session_end::kill_and_reap`], and the redist runner's `end_session` calls it; there is
//! no second copy of the wineserver choice (Pitfall 6).
//!
//! Inputs are data (D-06). The caller names the app id, the protected bottle names and the engine hints; this module
//! reads none of them from a store, and Rust never calls TS. Every effect on a bottle goes through
//! [`crate::ports::BridgeEngine::op`] (the engine's existing string ops): nothing under this module spawns, signals or
//! deletes itself, and `steamBridgeInstallPortComplete.test.ts` holds that as a source rule.
//!
//! Secret hygiene (T-28-04): no log line carries a path or a setting.

/// The one session end: choose the bottle's wineserver, kill it, reap what it left (96.1-02, OD-1).
pub mod session_end;
