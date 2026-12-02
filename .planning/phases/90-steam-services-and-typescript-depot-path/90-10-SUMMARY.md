---
phase: 90-steam-services-and-typescript-depot-path
plan: 10
subsystem: steam
tags: [rust, steam, refresh, store, compare-and-set, golden-replay, steamsvc]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-02 the gamelib-steamsvc crate and the scripted golden loader; 90-06 golden/refresh (42 cases) recorded from rustRefresh.ts
provides:
  - Store::set_if_unchanged, Store::set_if_still_absent and CasOutcome (Applied, Stale, Absent) in gamelib-store, atomic under the store's one lock
  - RefreshRoots, InputHost, RefreshArgsBody, InstallState, AcfInstall, InputsError and build_refresh_inputs in gamelib-steamsvc
  - snapshot_metadata, apply_metadata_updates and MetadataApply (applied, stale, refused)
  - bridge_allowlist_seed_ids and known_fix_mac32_app_ids
affects: [90-13, 90-14, 90-18]

status: complete
commits: 3
plan_head_before: 3a5e6cb9a247d98cb765bdc3a72dc03cd9140dd0
plan_head_after: 9668d0233376501682b15bff3ede5bf17c074052
actuals:
  tokens: 21000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A read-compare-write that must not interleave with another writer runs in a lock-held helper (apply_locked) that the plain apply also uses, so the two cannot drift"
    - "A golden that the oracle pinned with a stand-in (the fixed two-id allowlist) is compared whole except for that one field, which is checked on its own terms on both sides"
    - "The TS write a golden case made mid-Refresh is read back from the recorded outcome (an entry the file holds that is not the Refresh's update) and replayed into the store before the apply"

key-files:
  created:
    - src-tauri/crates/gamelib-store/tests/set_if_unchanged.rs
    - src-tauri/crates/gamelib-steamsvc/tests/refresh_inputs.rs
    - .planning/todos/pending/2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame.md
  modified:
    - src-tauri/crates/gamelib-store/src/host.rs
    - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
    - src-tauri/crates/gamelib-steamsvc/Cargo.toml
    - src-tauri/Cargo.lock

key-decisions:
  - "set_if_unchanged takes the value as it was read; a value that was absent when read has its own method, set_if_still_absent, so a new appId that is still absent applies (as the TS compare of undefined with undefined did) while Absent keeps its plan meaning: there was a value to compare and it is gone"
  - "The CAS compare is isDeepStrictEqual, not Obj's order-sensitive equality: object key order is ignored, array order is kept, 1 equals 1.0"
  - "build_refresh_inputs returns Result<(RefreshArgsBody, Vec<String>), InputsError> instead of the bare tuple: a non-numeric SizeOnDisk and a malformed bundled allowlist were thrown errors in the TS, and the caller (90-13) maps them to sync-failed or a Mac fallback"
  - "InputHost holds an Arc<KnownFixCtx> (its paths are the three layers), not bare directories: read_known_fixes takes the context, and routing its warnings through the engine log is the point of reusing the reader"
  - "apply_metadata_updates takes a &dyn Clock: the TS CacheStore.set stamped __timestamp.<appId>, so the apply needs the time"
  - "snapshot_metadata moved from Task 3 to Task 2: the golden replay needs it to build the metadata input, and it is an input builder"

patterns-established:
  - "Refresh replays compare the arguments minus source; the oracle's two-id allowlist and the owner-held previousGames are the two stand-ins, handled by name"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "Store::set_if_unchanged applies, goes stale or reports absent under the store's one lock, persists and queues one change like set, and a read-only or evicted store refuses as set does"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-store/tests/set_if_unchanged.rs"
        status: pass
    human_judgment: false
  - id: D2
    description: "build_refresh_inputs reproduces the recorded steamcm_refresh arguments (everything except source) for the 35 of 42 golden/refresh cases that reached the call, from each case's seed files and roots"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/refresh_inputs.rs"
        status: pass
    human_judgment: false
  - id: D3
    description: "apply_metadata_updates leaves the recorded steam_metadata bytes for the 21 golden/refresh replies that carry updates, skips an entry a TS writer changed or added, and files the queued-frame window as a todo"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/refresh_inputs.rs"
        status: pass
    human_judgment: false

duration: 19min
completed: 2026-12-02
---

# Phase 90 Plan 10: Refresh inputs and the metadata compare-and-set Summary

**Every Refresh input is now built in Rust from the roots the shim passes, and the `steam_metadata` apply keeps its stale skip through an atomic `Store::set_if_unchanged`, both proven byte for byte against golden/refresh.**

## Performance

- **Duration:** 19 min (2026-12-02T05:31:49Z to about 05:51Z, plus this SUMMARY)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 7 changed (3 created, 4 modified), 3 commits

## Accomplishments

- **P-05, `Store::set_if_unchanged`:** the apply body moved into a lock-held `apply_locked` that `apply_inner` and the new compare-and-set both call, so the read, the compare and the write are one critical section. Outcomes are `Applied(rev)`, `Stale` and `Absent`; a write that applies persists and queues one change exactly as `set` does. Ten tests, including eight threads comparing against one read (exactly one applies, seven are stale) and a `set` from another thread between two compare-and-sets.
- **P-04, the inputs:** `RefreshRoots` (`deny_unknown_fields`) plus `build_refresh_inputs` give `metadata`, `previousGames`, `installState` (native, bottle, bridge, incomplete), `bridgeAllowlist`, `knownFixMac32` and `isMac` in the TS field order. The native map reads `libraryfolders.vdf` in the strict mode (system library first, listed libraries filtered by existence), the bottle map only on macOS, the bridge map only for the bottle the resolver names for an app. The allowlist is `include_str!` of `bridge-allowlist.json`, validated like the zod schema (version 2, non-empty seed, numeric ids). `knownFixMac32` is empty off Apple silicon, otherwise the `<id>-steam.json` files of the three layers whose `read_known_fixes` says `macArch: "32"`.
- **Golden replay:** `refresh inputs: compared 35 of 42`. Seven cases never reached `steamcm_refresh` (deferral, two refusals, no steamID, not a Rust lease, the failed inputs read, the Mac no-grant case) and are skipped by name with the reason. Building the inputs wrote nothing under the profile (the file tree is compared before and after, D-17).
- **The metadata apply:** `apply_metadata_updates` runs per appId in update order: `set_if_unchanged` against the sent entry, or `set_if_still_absent` when the entry was not sent; an applied entry also gets `__timestamp.<appId>`. It logs `written=` and `staleSkipped=` counts only. `refresh metadata: compared 21`: every golden reply that carries updates leaves the recorded file, including `changed-by-ts-before-apply-skipped`, `new-appid-written-by-ts-skipped` and `rewritten-equal-still-applied`.
- **Residual window filed:** `2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame.md` (`severity: minor`, `platform: any`, `ready: code`).

## Task Commits

1. **Task 1 (tracer): `Store::set_if_unchanged`** - `984a1cd2f`
2. **Task 2: the roots-driven inputs, allowlist and Mac32 list against golden/refresh** - `475c914c6`
3. **Task 3: the metadata apply over the compare-and-set, and the residual-window todo** - `9668d0233`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default end-of-phase mode, automated-only verify): the ten compare-and-set tests, the whole gamelib-store suite (149 unit tests and the integration tests), clippy and fmt all passed before the expansion tasks.

## Verification

- `cargo test -p gamelib-store`: all suites pass; `--test set_if_unchanged`: 10 passed.
- `cargo test -p gamelib-steamsvc --test refresh_inputs`: 15 passed, printing `refresh inputs: compared 35 of 42` and `refresh metadata: compared 21`. The whole gamelib-steamsvc suite passes.
- `cargo clippy -p gamelib-store --all-targets -- -D warnings` and `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings`: clean. `cargo fmt -p ... --check`: clean for both crates.
- `pnpm planning-gates`: 12 of 12 pass. `cargoFeatures.test.ts` (the Cargo.lock crate-name pin): 12 passed. The todo is prettier-ignored (`--file-info`).

## Decisions Made

See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Two dependencies added to gamelib-steamsvc**
- **Found during:** Task 2
- **Issue:** `installSize` is `filesize(n, { base: 2 })` and the `__timestamp` text is `js_date_string`; both already exist in `gamelib-info` (which `gamelib-steamlib` already links). The known-fix reader takes a `KnownFixCtx`, which holds an `EngineCtx`, so the replay needs `gamelib-engine`. Neither dependency was in the plan's `files_modified`.
- **Fix:** `gamelib-info` as a dependency and `gamelib-engine` as a dev-dependency of gamelib-steamsvc, rather than duplicating `filesize` and the JS date text. No new crate enters the lock; the only `Cargo.lock` change is two lines in gamelib-steamsvc's entry.
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/Cargo.toml`, `src-tauri/Cargo.lock`
- **Commit:** 475c914c6

**2. [Rule 2 - Missing critical functionality] `set_if_still_absent`, and a numeric-appId guard**
- **Found during:** Tasks 1 and 3
- **Issue:** The plan's `set_if_unchanged(key, expected: &Json, ...)` cannot express "was absent when sent and is still absent", which the TS compare treated as equal (the `new-appid-applied` golden); and a Refresh reply key reaching `store.set` is a dot path, so a hostile or malformed key would write into a nested path.
- **Fix:** `Store::set_if_still_absent` as the absent-sent sibling; `apply_metadata_updates` refuses any key that is not a numeric app id (counted as `refused`, never written), as `steamlib`'s own `numeric_app_id` guard does.
- **Files modified:** `gamelib-store/src/host.rs`, `gamelib-steamsvc/src/refresh_inputs.rs`
- **Commits:** 984a1cd2f, 9668d0233

**3. [Rule 1 - Interface refinements, all additive] Signatures differ from the plan's text**
- `build_refresh_inputs` returns a `Result` (a TS inputs read could throw), `apply_metadata_updates` takes a clock, `MetadataApply` has a third `refused` field, `InputHost` carries an `Arc<KnownFixCtx>`, and `snapshot_metadata` landed in Task 2. 90-13 and 90-14 should call it with those shapes; their text says `RefreshHost { ..., knownfix dirs }`, which becomes the context the shell already holds.

**4. [Scope note] The oracle's fixed allowlist**
- The goldens record `["220","730"]` (the oracle replaced `seedIds` so a data edit does not rewrite 42 files), so the replay cannot compare the bundled list to the golden. It asserts the recorded list is that fixed pair, asserts the built list equals the bundled seed list, and compares everything else whole. The plan's unit-test sentence (seed count equals the TS count at test time) is covered by the bundled-allowlist parse test plus that comparison.

## Authentication Gates

None.

## Issues Encountered

- Windows legs are not run here. `node_join` mimics `path.join` for the host separator (unit-tested for both separators), the replay normalises backslashes and the home to `<HOME>` before comparing, and the vdf seed doubles a Windows home's backslashes. The three-OS CI legs are the proof.
- The bridge map attribution depends on the shim sending `bridgeRootByApp` for every app that could be installed in a bridge bottle. The P-04 shape is keyed by app id, and the TS resolver answered for any id, not only library ids. If 90-18's `buildRefreshRoots` sends only the library's ids, a bridge install of a game the library does not yet hold would not be attributed. Noted for 90-18 to cover (for example by including the ids found in the ready bottles).

## Known Stubs

None.

## Threat Flags

None. The only new surface is `RefreshRoots` (T-90-29 in the plan): its paths are read-only scan bases (ACF and VDF reads), it rejects unknown fields, and nothing here spawns or writes outside the `steam_metadata` store.

## Self-Check: PASSED

All five files exist, commits `984a1cd2f`, `475c914c6` and `9668d0233` are ancestors of HEAD, `pub fn set_if_unchanged` appears once in `host.rs`, and `bridge-allowlist.json` is referenced by `include_str!` in `refresh_inputs.rs`.
