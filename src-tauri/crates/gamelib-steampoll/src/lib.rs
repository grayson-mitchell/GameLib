//! Tauri-free port of the Steam install, uninstall, update and running-app poll state machines
//! (Phase 80). The shell implements [`host::PollHost`]; tests use `testing::RecordingHost`.
//! Since Phase 89 the polls apply every library-state event in process through [`host::StateSink`]
//! (implemented by the library owner, `gamelib-steamlib`); there is no outbox, ack, retry or `seq`.
//!
//! Contract (same as `gamelib-depot`): results, not errors. `dispatch` returns `Err` only for bad
//! args, an unknown op or a panic (`{op}:panic`).
//!
//! Logging rule (T-28-04 / T-80-02): log appId, kind and counts only, never args, payloads or
//! paths that carry a user name.
//!
//! # Phase 80 design record
//!
//! - R1 (replaced by Phase 89): the outbox and the sidecar-reconnect scenarios are gone. `surface_dead_sidecar`
//!   still restarts or exits the whole app, and the polls no longer queue anything for a sidecar: each state
//!   event is applied in process by the library owner (`gamelib-steamlib`, `StateSink for Owner`), so there is
//!   no "not yet READY" or "ack timeout" case. See that crate's design record.
//! - R2 (replaced by Phase 89): the `SteamGameInfo` is built, `pushGameToLibrary` emitted and `gameStatusUpdate`
//!   sent by the owner, in that order (the entry is pushed before the poll's own status and notification). The
//!   TS handler, the ack and the title round trip are deleted; the owner holds the title the notifications use.
//! - R3 (replaced by Phase 89): the restart-hold store (`steam_restart_hold`) has one writer, this crate. The
//!   TS poll loops and the polls flag that chose between the two writers are deleted, so the store is written
//!   by Rust on every run and the file layout (`__timestamp.<appId>` keys included) is unchanged.
//! - R4 (item 4): runtime = a crate-private `OnceLock<tokio::runtime::Runtime>` (multi-thread,
//!   2 workers, as gamelib-depot), exposed only as a `Handle`. The `Registry` spawns on a `Handle`
//!   it is given, so tests pass `Handle::current()` under `#[tokio::test(start_paused = true)]`
//!   and the shell passes `runtime::handle()`. Rationale: keeps the crate free of the
//!   shell's async runtime, matches the depot precedent, and lets 7200-tick scenarios run in
//!   paused time.
//! - R5 (replaced by Phase 89): the resume breadcrumbs are the owner's resume group (`Owner::resume`). The poll's
//!   `installIncomplete` event is applied by the owner in process, and the breadcrumb-on-disk check is the owner's
//!   boot reconcile (`gamelib-steamlib`, `reconcile.rs`). The boot path that restarted polls is gone (D-09, 81 D-11).
//! - R6 (replaced by Phase 89): Rust owns the probe and the verdict: the owner writes the Mac arch group
//!   (`gamelib-steamlib`, `mac_arch.rs`) and sends the one-way `steamMacArchVerdict` frame the i386 prompt starts
//!   from. The TS prompt and its reinstall stay until Phase 90.
//! - R7 (replaced by Phase 89): `markManagedBySteam` is still emitted directly by Rust as `gameStatusUpdate` and
//!   touches no sidecar state (D-04). The in-flight flag of a native install is read per tick through
//!   `StateSink::native_in_flight`; the library owner holds it from the run tokens the TS sends
//!   (`steamlib_session_native`, D-26), so Rust never calls back into TS per tick (D-06).
//! - Quick 261231-gjo: `client_updates` watches the updates the Steam client runs by itself, one more task on
//!   the `Registry`. It reads Steam's log and manifests and pushes `steamClientUpdates`; it asks Steam for
//!   nothing and sends no game status.

pub mod acf_copies;
pub mod acf_state;
pub mod adoption;
pub mod adoption_evidence;
pub mod app_state;
pub mod client_updates;
pub mod constants;
pub mod dispatch;
pub mod effects;
pub mod events;
pub mod hold_migration;
pub mod host;
pub mod install_loop;
pub mod install_once;
pub mod mac_arch;
pub mod monitor;
pub mod profile;
pub mod progress;
pub mod registry;
pub mod running;
pub mod running_scan;
pub mod runtime;
pub mod steam_process;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod uninstall;
pub mod update;
pub mod win_live;

pub use dispatch::{dispatch, OPS};
