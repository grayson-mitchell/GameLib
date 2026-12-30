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
//!
//! # 90.2 gate item to golden (D-03, D-12)
//!
//! Phase 90.1 has no live gate (D-03): its defects would surface in Phase 90.2's operator gate (`90.2-HUMAN-UAT.md`,
//! the six items of `90-CONTEXT.md` D-12). When a gate item fails, check the goldens below first. They live under
//! `tests/fixtures/golden/<family>/<case>.json`, and every case file carries a `tag` (the gate item it localises), so
//! `grep -l '"tag": "<tag>"' tests/fixtures/golden/*/*.json` lists a group. A family's own `golden_<family>.rs`
//! replays it, each family's `MANIFEST.json` pins its case count, and `tests/gate_tags.rs` holds every tag below at
//! five cases or more. The counts in brackets are each family's cases with that tag.
//!
//! | Gate item | Check first | Tag, families and case ids |
//! | --- | --- | --- |
//! | 1. Refresh mid-install, launch, uninstall | the native install surviving a mid-download Refresh (the run, its lease and its progress), the installed size, then the uninstall | `refresh-during-install` (178 cases). `install_flow` (16): `install_flow--join-live-run`, `install_flow--teardown-then-restart`, `install_flow--lease-refused-not-signed-in`, `install_flow--error-classified`. `install_job` (11): `install_job--outcome-done`, `install_job--outcome-cancelled`, `install_job--abort-raced-finished-job`. `plan_build` (24): `plan_build--single-depot-ok`, `plan_build--lease-refused`, `plan_build--retry-depot-key-fails-once`. `progress` (3): `progress--install-sequence`, `progress--unchanged-counter-resend`. `errors` (53): `errors--classify-not-signed-in`, `errors--rust-outcome-cancelled`. `install_location` (26): `install_location--target-primary-from-pics`, `install_location--target-installdir-from-acf`. `uninstall` (16): `uninstall--gamelib-delete-ok`, `uninstall--delegate-steam-uninstall`, `uninstall--gamelib-refused-running-app-id`, `uninstall--gamelib-remove-failed-part-way`. The Refresh itself is Phase 90's (`gamelib-steamsvc`, `refresh--install-in-flight`) |
//! | 2. Update badge | detection and the cached state behind the badge, the update, its estimate and the pre-launch prompt | `update-badge` (108 cases). `update_detect` (37): `update_detect--registered-acf-update-pending`, `update_detect--registered-reached-known-target`, `update_detect--invalidate`, `update_detect--pics-timeout-keeps-prior`, `update_detect--prompt-answer-update-now`, `update_detect--prompt-answer-dont-ask-again`. `update_native` (15): `update_native--installapp-ok`, `update_native--already-current-invalidates`, `update_native--acf-pending-target`. `update_estimate` (22): `update_estimate--estimate-ok`, `update_estimate--info-registered-acf-changed-redetects`. `plan_select` (19): `plan_select--retire-gone-depots`, `plan_select--beta-key-from-acf`. `install_job` (2): `install_job--job-update-finalize-spec`. `progress` (1): `progress--update-sequence` |
//! | 3. Upgrade and crash survival | a `kill -9` mid-install then reopen (incomplete and resumable), the boot reconcile, a game removed outside GameLib | `crash-boot-reconcile` (55 cases). `resume_cancel` (32): `resume_cancel--resume-verify-and-finalize`, `resume_cancel--resume-verify-failed-honest-finalize`, `resume_cancel--resume-missing-target`, `resume_cancel--queue-head-installed-clears-breadcrumb`, `resume_cancel--cancel-delete-partial`, `resume_cancel--cancel-refuses-installed-at-start`. `install_flow` (3): `install_flow--cancel-marks-incomplete`, `install_flow--installed-at-start`. `uninstall` (12): `uninstall--gamelib-removed-outside`, `uninstall--gamelib-refused-install-in-progress`. `install_location` (4): `install_location--acf-installdir-present`. `install_job` (2): `install_job--zero-depot-finalize-cancelled-preserved`. `bridge_job` (2): `bridge_job--resume-verify`. The library, badges and sign-in surviving the upgrade are Phase 89's and 90's goldens |
//! | 4. Mac Steam adoption and restart-on-Play | the hand-off to Mac Steam: InstallApp through the helper, the `steam://install` open and the delegated poll | `mac-steam-managed` (25 cases). `install_flow` (7): `install_flow--native-ok-handoff`, `install_flow--handoff-installapp-ok`, `install_flow--handoff-open-and-poll`, `install_flow--handoff-client-not-ready`. `helper` (16): `helper--install-ok`, `helper--install-ok-library-path`, `helper--install-timeout-with-result-line`, `helper--install-helper-missing`. `install_location` (1): `install_location--library-root`. `plan_select` (1): `plan_select--bottle-windows-on-mac` |
//!
//! Item 4's pending-adoption record, adoption tail and restart-on-Play are TypeScript in the interim route shell
//! (`installRouteShell.ts`, deleted in 90.2) and 90.2's own code, not a 90.1 golden. Items 5 (sign-in) and 6 (redeem
//! errors) are Phase 90's: see the `gamelib-steamsvc` crate doc; no 90.1 case carries their tags. A case tagged `none`
//! (71) has no gate item.

// The beta branch read (90.1-09).
pub mod beta;
// What a bridge bottle holds beyond its game (quick 261231-cdj).
pub mod bridge_contents;
// The bottled uninstall (96.3-11).
pub mod bottle_delete;
// Bridge-bottle facts (90.1-09).
pub mod bridge_facts;
// Bridge follow-up ops (90.1-18).
pub mod bridge_ops;
// Cancel and delete (90.1-16).
pub mod cancel_delete;
// The context the shell builds per op (90.1-19).
pub mod ctx;
// Install-tree deletion (90.1-13).
pub mod delete;
// Error words and their mapping (90.1-11).
pub mod errors;
// Download size estimates (90.1-17).
pub mod estimate;
// The helper runner wrapper (90.1-13).
pub mod helper;
// The depot `JobHost` implementation (90.1-10).
pub mod host;
// Install (90.1-15).
pub mod install;
// The depot job run (90.1-12).
pub mod job;
// The install target and installdir rules (90.1-09).
pub mod location;
// The op dispatcher (90.1-19).
pub mod ops;
// Opt-in DLC and depots (90.1-17).
pub mod opt_in;
// The install plan (90.1-12).
pub mod plan;
// The ports every op runs against and the `InstallCtx` that bundles them (90.1-02).
pub mod ports;
// The Tauri-free production port implementations (90.1-02).
pub mod prod;
// Progress frames (90.1-11).
pub mod progress;
// The download queue head (90.1-16).
pub mod queue_head;
// Redistributables (90.1-18).
pub mod redist;
// The shared redistributable cache's FIFO lock table (95.1-04).
pub mod redist_locks;
// Resume (90.1-16).
pub mod resume;
// Depot retirement (90.1-09).
pub mod retire;
// Depot selection (90.1-09).
pub mod select;
// Uninstall (90.1-13).
pub mod uninstall;
// Update (90.1-14).
pub mod update;
// Update information (90.1-17).
pub mod update_info;
// Updates through the native Steam client (90.1-17).
pub mod update_native;
// Verify and validate (90.1-13).
pub mod validate;
