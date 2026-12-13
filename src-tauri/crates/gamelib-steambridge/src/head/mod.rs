//! The Rust bridge launch head (Phase 97).
//!
//! The head is what prepares a bridged Play before the session [`launch`](crate::session::launch) op runs: the arm
//! decisions, the wine command's settings and the per-arm files. It is built dark here, behind goldens recorded from the
//! TypeScript head (D-13): `head::run` lands in 97-10, and nothing calls any of this live until the 97.3 cutover. Until
//! then the TypeScript head supplies the launch op's input and the op checks it (D-11).
//!
//! Submodules:
//! - [`wine_log`] (97-05): the DRM and overlay wine-log paths Rust builds itself, confined to the GameLib trace roots.
//! - [`ports`] (97-07): the head's effect ports (`KnownFixPorts` so far; 97-08 to 97-10 add theirs) and [`prod`] their
//!   production fills.
//! - [`known_fixes`] (97-07): the per-game known-fix applier: tier-1 env, winetricks verbs and `runInPrefix`, the tier-2
//!   registry and dllOverrides, the GStreamer overlays, the GameMaker default, the shim cfg lines, the launch command
//!   parts, the DLL-override table and the per-game env.
//! - [`notices`] (97-08): every notice the head sends, its copy and the order of its side effects, held to the
//!   `notices` goldens.
//! - [`connectivity`] (97-08): the fresh, bounded, fail-open offline check a Play runs (`connectivityNow.ts`), held to
//!   its TypeScript unit test case for case.
//! - [`engine`] (97-09): TCP engine selection (`selectLaunchEngine`): the offline refusal, the decision, the built-in
//!   engine download, the selection check, the bottle prepare with its refusal arms, the record and the toast, held to
//!   the `launch_head` engine cases.
//! - [`settings`] (97-09): the bridge bottle settings composition (`getBridgeBottleSettings`) and the per-app
//!   `RunnerRegistry` 97.1 (the DRM runner) and 97.2 (the overlay runner) insert their entries into.

pub mod connectivity;
pub mod engine;
pub mod known_fixes;
pub mod notices;
pub mod ports;
pub mod prod;
pub mod settings;
pub mod wine_log;
