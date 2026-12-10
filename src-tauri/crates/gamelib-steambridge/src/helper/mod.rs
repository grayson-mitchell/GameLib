//! The native bridge helper (Phase 96, D-02): the Rust side of the long-lived arm64 host helper that
//! `bridge_helper.c` builds. The helper is a `SpawnClass::Helper` child, one per appId (D-51-01, D-51-03).
//! This module holds the pure parts first: the wire codec ([`protocol`]); later plans add the spawn, the
//! readiness probe, the other-session guard and the per-app registry on the ports in [`ports`].
//!
//! Rust never calls TS (95 D-03): every effect is a port. The per-spawn secret never enters a log line
//! (T-28-04): it has no `Debug` or `Display`, and no type here that holds one derives either.

/// The helper's stderr line grammar and the line relay (`helperSpawn.ts` twin).
pub mod lines;
/// The helper's wire codec: the length-prefixed request and response frames (`protocol.ts` twin).
pub mod protocol;
/// The per-spawn secret: 32 OS-RNG bytes as 64 lowercase hex characters.
pub mod secret;
