//! The Steam library state owner (Phase 89, STM-01, D-03).
//!
//! # Design record
//!
//! One Rust owner holds the Steam library: the entries the renderer shows, the order they are written
//! in, and the one `rev` counter that orders every change. The polls (`gamelib-steampoll`) feed it in
//! process; it never feeds them. Nothing depends on this crate except the shell.
//!
//! ## The four field groups (D-10)
//!
//! An entry is one object, and each key has exactly one writer group:
//!
//! - **install**: `is_installed` and `install` (`install_path`, `install_size`, `platform`, `version`).
//!   A clear has two forms: `install: {}` on a full uninstall, and `install: {steamResumePending: true}` when
//!   the install-state diff clears an entry whose native manifest is there but not fully installed
//!   (`write_cleared_resumable`, quick 261204-wqi). Written only by `install_set`, `install_clear`,
//!   `install_survivor`, `bridge_uninstalled` and the reconcile diff (`groups.rs`).
//! - **resume**: the `install.steamResume*` breadcrumb keys (`RESUME_GROUP_KEYS`). Written by
//!   `Owner::resume` (`ResumeOp`), which all four TS writers of `steamResumePending` now call, and by the
//!   one install-group write above, which sets `steamResumePending` alone.
//! - **owner_meta**: titles, art, store facts (`OWNER_META_KEYS`). Written only by the Refresh apply and the
//!   enrichment apply (`refresh.rs`), which merge into the entry the owner holds *now* and never write an
//!   install, resume or mac_arch key onto it.
//! - **mac_arch**: the Mach-O verdict (`mac_arch.rs`: `apply_mac_arch_verdict`, `seed_known_fix`), also written
//!   into `steam_metadata` as sub-keys.
//!
//! A group op touches no key outside its group. The install ops replace the whole `install` object, as
//! the TS `{...existing, is_installed, install: {...}}` does, so the resume keys inside it go with it.
//!
//! ## The owner (`owner.rs`)
//!
//! A mutex-guarded [`owner::Owner`]. Entries are held as ordered [`gamelib_store::json::Json`] objects
//! and edited with `Obj::insert_js`, never as `serde_json::Value` or a serde struct, because key order is
//! part of the bytes of `steam_library.json`. The map of entries is insertion ordered (an `IndexMap`),
//! not an `Obj`, because an `Obj` would sort the integer-like appIds the way a JS object does and the TS
//! holds a `Map`. An op mutates under the lock, bumps `rev`, and appends its effects (a frontend emit, a
//! notification) to a queue under that same lock; one drainer delivers them in order after the lock is
//! released. Nothing is written to disk and nothing is emitted while the lock is held.
//!
//! ## Persistence (`persist.rs`, D-12)
//!
//! A change marks the store dirty. A 300 ms trailing window with a 2 s maximum wait writes
//! `steam_library` once, through `CacheView::set("games", ...)`, so `__timestamp.games` and the version
//! envelope are byte-identical to what the TS wrote. [`persist::PersistClass`] chooses per op:
//! `Immediate` writes before the op returns (the resume breadcrumb start), `Coalesced` joins the window,
//! `Skip` pushes to the renderer without persisting: no op of the owner uses it any more, it is what the
//! tests load a library with. A pending write
//! holds a `gamelib_core::shutdown::global()` registrant until it lands, and `Owner::flush(bound)` is the
//! exit drain: it writes within the bound it is handed.
//!
//! A string longer than 4096 code points is truncated at a char boundary, never rejected (D-08): a
//! corrupt ACF must still move install state.
//!
//! ## The mirror protocol (D-01, D-02, `mirror.rs`)
//!
//! The sidecar keeps a read-only copy of the library, because the sync readers (`SteamGame.getGameInfo()` and
//! the rest) must stay sync until Phase 90 ports them. Every op that moves `rev` queues one `MirrorFrame`
//! (`steamLibraryChanged`) under the owner lock; one writer thread, holding no owner lock, sends them in
//! `rev` order. The queue is bounded (`MIRROR_QUEUE_CAP`): an overflow drops what is queued and queues one
//! `full: true` frame at the current `rev`. `Owner::resend_full` does the same when the sidecar says READY, since
//! a frame sent before it existed was dropped, and the TS boot pull (`steamlib_snapshot`, bounded at
//! `STEAM_LIBRARY_PULL_BOUND_MS`) fills the mirror before the first frame can. Every write op answers
//! `{ rev, entry }` and the TS shim applies that reply to the mirror before its promise resolves (D-02), so a
//! caller that awaits a write reads it back. The mirror has no writer of its own: `steamLibraryStore` and
//! `steamSyncStore` are deleted (D-28 leaves `steam_metadata` and `macArchStore` for 97 and 92).
//!
//! ## The session flags and the token registers (D-03 group 2, D-26, `session.rs`)
//!
//! Rust owns the native-in-flight and aborted flags and `bridgeFailedThisSession`; the install poll reads the
//! flag every tick through `StateSink::native_in_flight`. A flag survives the process boundary and a promise
//! does not, so the TS keeps the join tables `nativeInstallsInFlight`, `bridgeLaunchesInFlight` and
//! `bridgeLaunchBottles` (compared by identity, with a synchronous check-then-register). Per appId the owner
//! keeps three registers, `begun`, `ended` and `aborted`, each raised with `max(register, token)` by an op that
//! carries the run's per-boot token. Max is commutative and idempotent, so the order the shell's worker threads
//! deliver `Begin` and `End` in cannot leave an app marked in flight, which is what the serialised push of
//! `MirroredInFlightMap` was for (80-REVIEW C-WR-06).
//!
//! ## The run ledger and its Phase 90 hook (D-11, D-29, `runs.rs`)
//!
//! Every install, update, uninstall or launch run gets a `RunToken`. A status from a token that is not the
//! app's current run is dropped, and within a run a status ranked below the accepted one is dropped
//! (`launching < playing < done`, `installing < done`). In 89 only the Rust poll statuses use it. Phase 90
//! routes the TS `gameStatusUpdate` emitters (`steamLaunchWatch` and the others) through
//! `RunLedger::begin_run`, which is public for that.
//!
//! ## Boot, reconcile and their bounds (D-13, D-21, `reconcile.rs`)
//!
//! `Owner::open` serves the persisted store at once, so the first render waits for nothing, and rewrites the
//! stale art URLs. A reconcile then corrects it against the ACFs (`ReconcileMode::Boot`, `Focus`,
//! `AfterRefresh`, `RestoreLocal`). It holds a `global()` registrant only while it runs and gives up at
//! `RECONCILE_BOUND_MS`; each root is one blocking read awaited against the deadline and the shutdown token,
//! and a pass that stops early applies what it has. A correction is an ordinary install-group op, so a pass
//! that finds nothing moves no `rev` and writes nothing.
//!
//! ## Persist classes and the window (D-12, `persist.rs`)
//!
//! `PersistClass::Coalesced` joins a window of `COALESCE_TRAILING_MS` (300 ms) of quiet, never longer than
//! `COALESCE_MAX_WAIT_MS` (2 s) after the first change, and is one write whatever it touched, so a Refresh of
//! 409 games is one write. `Immediate` writes before the op returns and is what the resume breadcrumb start
//! uses; Phase 90's ops can call it too. `Skip` pushes to the renderer and persists nothing: no op of the
//! owner pushes without persisting any more (the resume clear, the boot surface and the enrichment, which
//! the TS pushed and never wrote, were the last), and the tests load a library with it.
//!
//! ## The two one-way frames (D-27)
//!
//! `steamAdoptionState` (`sink::ADOPTION_STATE_FRAME`, `[{appId, adopted, signedIn, steamRunning}]`) and
//! `steamMacArchVerdict` (`mac_arch::MAC_ARCH_VERDICT_FRAME`) go to the owner host with no ack, retry or outbox.
//! The first feeds the adoption page status: the shell's host hands it in process to the steamlaunch slice
//! (90.2-25), which retired the sidecar's listener. The second goes to the sidecar and starts the i386 recovery
//! prompt, TS state that stays until its schedule row's phase. Nothing in the shell or the sidecar waits on
//! either.
//!
//! ## What the polls call (D-10, D-26, `sink.rs`)
//!
//! `impl StateSink for Owner` applies each poll event in process through the field-group ops and answers with
//! the outcome the poll reads. There is no `seq`, no replay and no ack: the Phase 80 handler, outbox and ack
//! are gone (SC2). The update cache (`updates.rs`, D-03 group 3, D-24) and the Mac arch group
//! (`mac_arch.rs`, D-04) are ops of the same owner; update badges are pulled on demand from this cache
//! (`getSteamUpdateInfo`, D-31) and nothing pushes them.
//!
//! ## The D-26 join tables and what Phase 90 plugs into
//!
//! Phase 90 deletes the shims and the mirror with the TS callers they serve (`nativeInstallsInFlight` in 90, the
//! two bridge tables in 96), and calls the field-group ops, `PersistClass::Immediate` and `RunLedger::begin_run`
//! directly. The poll controls (`installPolling`, `uninstallPolling`, `runningPoll`, `rustSteamPoll`) are the
//! only poll TS left (D-30) and go the same way.

pub mod census;
pub mod dispatch;
pub mod entry;
pub mod groups;
pub mod mac_arch;
pub mod metadata;
pub mod mirror;
pub mod owner;
pub mod persist;
pub mod reconcile;
pub mod refresh;
pub mod runs;
pub mod session;
pub mod sink;
pub mod updates;
