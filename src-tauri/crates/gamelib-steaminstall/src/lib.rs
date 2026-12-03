//! Tauri-free Steam install, update, uninstall, verify and depot orchestration (Phase 90.1, STM-02).
//!
//! What moved here: the TypeScript Steam install path (`steam/install*`, `steam/update*`,
//! `steam/uninstall*`, the depot plan and job orchestration, the redistributable and bridge
//! follow-ups) that ran in the sidecar and drove the CM client, the 89 owner, the poll crate and the
//! depot crate through rustInvoke. The crate calls those crates directly; none of them calls back,
//! and nothing but the shell depends on this one (D-04, D-17).
//!
//! The sync-entry rule. Every op entry point is synchronous and is never called from inside an
//! async execution context: the shell runs each op on its own plain thread (or a `spawn_blocking`
//! worker). A CM or services future runs through `gamelib_steamcm::asyncapi::call_blocking`, which
//! spawns it onto the steamcm runtime and waits off-runtime; a depot job runs through
//! `gamelib_depot::dispatch`. Nothing in the crate calls the steamcm sync facade or
//! `asyncapi::block_on`, both of which refuse with `steamcm:nested-runtime` from a `spawn_blocking`
//! worker.
//!
//! Secret hygiene (T-28-04): no depot key, refresh token, manifest request code or CDN URL is ever
//! logged or formatted into an error. Errors carry fixed codes; no port trait derives `Debug`.
//!
//! Every module is declared here now, each with the 90.1 plan that fills it, so no later plan edits
//! this file or `Cargo.toml`.

/// The beta branch read (90.1-09).
pub mod beta;
/// Bridge-bottle facts (90.1-09).
pub mod bridge_facts;
/// Bridge follow-up ops (90.1-18).
pub mod bridge_ops;
/// Cancel and delete (90.1-16).
pub mod cancel_delete;
/// The context the shell builds per op (90.1-19).
pub mod ctx;
/// Install-tree deletion (90.1-13).
pub mod delete;
/// Error words and their mapping (90.1-11).
pub mod errors;
/// Download size estimates (90.1-17).
pub mod estimate;
/// The helper runner wrapper (90.1-13).
pub mod helper;
/// The depot `JobHost` implementation (90.1-10).
pub mod host;
/// Install (90.1-15).
pub mod install;
/// The depot job run (90.1-12).
pub mod job;
/// The install target and installdir rules (90.1-09).
pub mod location;
/// The op dispatcher (90.1-19).
pub mod ops;
/// Opt-in DLC and depots (90.1-17).
pub mod opt_in;
/// The install plan (90.1-12).
pub mod plan;
/// The ports every op runs against and the `InstallCtx` that bundles them (90.1-02).
pub mod ports;
/// The Tauri-free production port implementations (90.1-02).
pub mod prod;
/// Progress frames (90.1-11).
pub mod progress;
/// The download queue head (90.1-16).
pub mod queue_head;
/// Redistributables (90.1-18).
pub mod redist;
/// Resume (90.1-16).
pub mod resume;
/// Depot retirement (90.1-09).
pub mod retire;
/// Depot selection (90.1-09).
pub mod select;
/// Uninstall (90.1-13).
pub mod uninstall;
/// Update (90.1-14).
pub mod update;
/// Update information (90.1-17).
pub mod update_info;
/// Updates through the native Steam client (90.1-17).
pub mod update_native;
/// Verify and validate (90.1-13).
pub mod validate;
