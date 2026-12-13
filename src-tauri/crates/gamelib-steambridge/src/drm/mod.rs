//! The DRM mode in Rust (Phase 97.1, D-13): the steamclient-layer launch, its trace and its census evidence.
//!
//! The DRM mode runs a Windows Steam game whose binary carries Steam's own wrapper against a patched `lsteamclient`
//! and a Valve client the bridge fetches, with no GameLib shim in the game. It was built in TypeScript (Phases 56 and 58)
//! and 97.1 moves it here, held at every step to goldens recorded from the TypeScript (record before port, 95 D-03).
//! Built dark until 97.3: nothing calls any of this live yet.
//!
//! The DRM boundary: nothing in this module edits a game exe, decrypts DRM or answers Steam's private protocol. The
//! patched `lsteamclient` runs inside the game's own process and only writes trace lines; GameLib reads them back.
//!
//! Submodules:
//! - [`catalogue`] (97.1-03): the `lsteamclient` component's pins, read from the one JSON the TypeScript wraps too;
//! - [`mode`] (97.1-03): the `[bridge-drm]` anchor, the `drm-<step>` notice reason and the step error;
//! - [`env`] (97.1-03): the launch environment and command parts of the one live launch form;
//! - [`paths`] (97.1-03): the on-disk layout under `<appFolder>/steam-bridge/drm/`;
//! - [`registry`] (97.1-03): the four `HKCU` `reg add` lists, the `user.reg` staging check and the Phase 52 marker;
//! - [`trace`] (97.1-02): the `[drm-trace]` line grammar, the `[bridge-drm]` launch anchor, the evidence the census reads
//!   out of an app log, the trace-file writer (`prepare_drm_trace_file`) and the relog writer (`relog_drm_trace`);
//! - [`valve_client`] (97.1-06): the genuine Valve client fetch: the three-host allowlist, the manifest and its own `sha2`,
//!   the in-process zip listing and extraction, the cache and the single flight;
//! - [`component`] (97.1-07): the `lsteamclient` component install: the catalogue-pinned archive fetch, the strict tar.gz
//!   extraction, a re-hash of all six files on every use, the `.so` unsign and the fail-closed `component-missing` and
//!   `component-verify` arms;
//! - [`valve_net`] (97.1-06): the production network of that fetch: one `reqwest` client, no redirect, byte caps, a running
//!   hash, a shutdown registrant and the quit token;
//! - [`ports`] (97.1-08): the stage's effect ports: the wine `reg add`, the bottle's processes and the depot select of a
//!   missing original;
//! - [`restore`] (97.1-08): the originals put back over every GameLib shim, and the TCP bridge's artifacts removed;
//! - [`restore_originals`] (97.1-08): the depot download of an original that has no backup, written as `<shim>.gamelib-orig`
//!   only (`restoreBridgeSteamApiOriginals`);
//! - [`stage`] (97.1-08): the `bottle-stage` step: restore, clean, copy the five client files in, write the four `HKCU`
//!   values, bounded and retried once;
//! - [`stage_log`] (97.1-08): the stage's own wine log, `<appId>-<id>.stage.wine.log`, link-safe, bounded and kept eight to an
//!   app;
//! - [`setup`] (97.1-09): the setup orchestrator: the TypeScript's step order, its failure arms and their notices, the runner
//!   registry effects, the wineserver ends, the progress frames, single flight per app and the shutdown contract, plus the
//!   `ensure_downloads` half the install-time prefetch runs;
//! - [`steps`] (97.1-09): the sub-steps of the setup as one port, and the production filling that composes the modules above;
//! - [`mac_steam`] (97.1-09): the `pgrep -x steam_osx` probe, a helper-class spawn;
//! - [`preflight`] (97.1-10): the DRM arm's preflight before the setup: the marker reconcile, the offline pre-check, the
//!   CrossOver-only pre-flight and the bottle's return to CrossOver, each refusal with its notice;
//! - [`prefetch`] (97.1-11): the `steambridge_drm_prefetch` op (D-15): the install-time warm-up of the downloads, separate from
//!   the install and the update, answering `{ status, step?, cause? }`, with the shell's host slot;
//! - [`seam`] (97.1-10): `ProdDrmSeam`, the head's two-phase DRM seam: the preflight, the setup and the launch preparation, still
//!   dark (D-13);
//! - [`launch`] (97.1-10): the launch preparation after the setup: Mac Steam's dylib check, the trace file, the anchor and the
//!   `C:\` paths, answering the [`crate::head::ports::DrmReady`] the head's one fire step starts.

pub mod catalogue;
pub mod component;
pub mod env;
pub mod launch;
pub mod mac_steam;
pub mod mode;
pub mod paths;
pub mod ports;
pub mod prefetch;
pub mod preflight;
pub mod registry;
pub mod restore;
pub mod restore_originals;
pub mod seam;
pub mod setup;
pub mod stage;
pub mod stage_log;
pub mod steps;
pub mod trace;
pub mod valve_client;
pub mod valve_net;
