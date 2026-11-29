---
phase: 89-steam-library-state
plan: 07
subsystem: steam-library-state
tags: [rust, owner, persistence, coalescing, shutdown, golden, steam]
status: complete

requires:
  - phase: 89-01
    provides: golden/poll_events and the fixture and manifest format (fileSha256 beside the parsed files)
  - phase: 89-05
    provides: golden/persist and the zod 4 string bound recorded in code points
provides:
  - "gamelib-steamlib: a Tauri-free crate holding the Steam library owner (ordered Json entries, one rev, an ordered effect queue drained after unlock)"
  - "the install field group (install_set, install_survivor, install_clear, bridge_uninstalled) and a property test that each touches only is_installed and install"
  - "D-12 persistence: a 300 ms trailing / 2 s max coalescing window, Immediate and Skip classes, a shutdown registrant while a write is pending, Owner::flush(bound), read-only and failure handling"
  - "byte replay of golden/persist (9 of 9) and of the 31 install-kind cases of golden/poll_events"
affects: [89-08, 89-09, 89-10, 89-11, 89-12, 89-13, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19, 89-21]

actuals:
  tokens: 28000
  tasks: 3
  commits: 5
plan_head_before: 7c7e415372851e7d7b8db1b5e9ab824112160513
plan_head_after: 7597bcf2658b5a4d11f11380aed9680caa0fa8b4

tech-stack:
  added: []
  patterns:
    - "entries are held in an insertion-ordered IndexMap keyed by appId and edited as ordered Json with Obj::insert_js; effects are queued under the lock and delivered by one drainer after it is released"
    - "a change bumps a generation counter; the writer snapshots under the lock, writes outside it and records the generation it wrote, so a change that lands mid-write stays dirty"
    - "a coalescer task holds only a Weak<Inner> while idle, so dropping the last Owner ends it"
    - "summary lines that plan verify commands grep for are written past libtest capture (report() in tests/common)"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/Cargo.toml
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/entry.rs
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/persist.rs
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_persist.rs
    - src-tauri/crates/gamelib-steamlib/tests/persist_window.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/persist/deltas.json
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - .github/workflows/rust-test.yml
    - src/backend/__tests__/cargoFeatures.test.ts
    - src-tauri/crates/gamelib-store/src/migrate/strip.rs

key-decisions:
  - "Entries live in an IndexMap<String, Slot> keyed by appId, not in a gamelib_store Obj: Obj::insert_js sorts integer-like keys the way a JS object does, and every Steam appId is integer-like, but the TS holds a Map (insertion order) and writes Array.from(map.values())"
  - "The 4096 bound counts code points (chars().count()), as zod 4 does and golden/persist pins, so the helper is clamp_code_points, not the plan's clamp_utf16"
  - "A pending write holds its shutdown registrant only until the write lands or fails: a store that cannot be written never holds the exit open, the entries stay dirty for the next change or flush"
  - "Owner::flush(bound) runs the write on its own thread and waits recv_timeout(bound), so a 0 ms bound returns at once and the write still lands"
  - "Owner::open_with_shutdown takes an explicit Shutdown so tests cancel and drain a private registry; Owner::open uses gamelib_core::shutdown::global()"
  - "STEAM_LIBRARY and STEAM_SYNC are defined in gamelib-steamlib/persist.rs: CacheParams' fields are public, so gamelib-info is untouched"

patterns-established:
  - "A named truncation delta is checked against an independent reference (the TS state truncated with chars().take(4096)) and must differ from the TS bytes, so a delta cannot hide a real difference"
  - "freshStores cases of the TS oracle (no store file before the first op) are replayed by loading the entries with PersistClass::Skip, so the first write is the file's first write"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "gamelib-steamlib crate registered in the workspace, rust-test.yml and the lockfile crate-name pin; the owner holds ordered Json entries and reproduces one installed poll event's entry, push and file bytes"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_poll_events"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/cargoFeatures.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "D-12 persistence: coalescing window (one write for a burst, a write by the 2 s cap), Immediate before return, Skip never dirties, registrant while pending, 0 ms flush does not block, read-only store never written, failures log once per kind and retry"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-steamlib/tests/persist_window.rs (10 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/persist replays byte for byte for 9 of 9 cases; the three over-bound cases are the named string-over-bound-truncated delta"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_persist"
        status: pass
    human_judgment: false
  - id: D4
    description: "The install field group (set, survivor, clear, bridge mark) and the 31 install-kind poll goldens replay entry, emits and bytes; each op touches no key outside is_installed/install"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_poll_events"
        status: pass
      - kind: unit
        ref: "groups::tests::install_set_survivor_and_clear_touch_nothing_outside_the_install_group"
        status: pass
    human_judgment: false

duration: 70 min
completed: 2026-11-29
---

# Phase 89 Plan 07: gamelib-steamlib owner, install group and D-12 persistence Summary

**A new Tauri-free `gamelib-steamlib` crate whose owner holds the Steam library as insertion-ordered ordered-Json entries, writes `steam_library.json` and `steam_sync.json` byte-identically to the TS on a 300 ms / 2 s coalescing schedule under the shutdown contract, and reproduces golden/persist (9 of 9) and 31 install-kind poll goldens.**

## Performance

- **Duration:** about 70 min (start time was not captured at the start of the run)
- **Completed:** 2026-11-29
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 12 created, 5 modified (the crate itself is 6 source files and 4 test files)

## Accomplishments

- **Owner (`owner.rs`).** `Owner` is an `Arc<Inner>` over a `Mutex<State>`: an `IndexMap` of `Slot { entry, rev }`, one `rev`, a `VecDeque` of effects (a frontend emit or a notification) appended under the lock and delivered by one drainer after it is released, in order. Nothing is written to disk and nothing is emitted while the lock is held. `OwnerHost` carries `emit_frontend`, `notify`, `host_platform` and `log`; `OpReply { rev, entry }` gives read-your-writes.
- **Install group (`groups.rs`).** `install_set`, `install_survivor`, `install_clear` and `bridge_uninstalled` write `is_installed` and `install` only, via `insert_js` (an existing key keeps its place). `install_size` is `format_file_size` over the bytes parsed as the TS `sizeOnDiskBytes` does (JS `Number`, non-finite or negative is 0), `platform` is the ported `installPlatformForSource`, `version` the ported `installVersionField`. A 2,000-round property test pins that each op touches no other top-level key and that `install: {}` and the fresh install object drop the resume keys (the one named exception).
- **Persistence (`persist.rs`).** `COALESCE_TRAILING_MS = 300`, `COALESCE_MAX_WAIT_MS = 2_000`. A change bumps a generation, takes the `steamlib-persist` registrant, and wakes the coalescer, which writes once through `CacheView::set("games", ...)` and `CacheView::set("syncedAt", ...)`. `Immediate` writes before the op returns, `Skip` never dirties, a read-only store is never written and holds no registrant, a failed write keeps the entries dirty, releases the registrant and logs one line per `io::ErrorKind` until a write succeeds. A cancelled shutdown token makes the coalescer write what is pending and stop. `Owner::flush(bound)` is the exit drain's entry.
- **Truncation (`entry.rs`).** Every string an op writes is cut to 4096 code points at a char boundary, never rejected, one log line per (appId, field) naming no value. `strip_invalid_optional` is the Refresh's strip (kept for 89-08).
- **Goldens.** `golden persist: compared 9 floor 9`; `golden poll_events(install): compared 31`. Replays compare the entry as ordered Json, the emits, and the bytes (fileText or sha256).
- **Measurement (A4/A8).** `persist_546kb_timing`: a 409-entry synthetic library of 513,607 bytes, median 21.9 ms per write over 10 writes (min 21.8 ms, max 22.9 ms) on this Mac. One write is two fsynced atomic writes of the whole `games` array (the value, then `__timestamp.games`), and the figure includes the flush thread's spawn. The research estimate was about 28 ms; it holds with margin.

## Task Commits

1. **Task 1 (tracer): the crate, an Owner on a fake profile, one `installed` golden to identical bytes** - `0079bd838` (feat)
   - Tracer gate: `<verify>` re-run in full (golden replay, clippy `-D warnings`, `cargo fmt --check`, `cargoFeatures.test.ts`, prettier over the two tracked files): green. A one-character edit to the golden (`1 MiB` to `1 MiC`) failed the replay at the entry assertion; the golden was restored.
2. **Store fix found by Task 2: string bounds count code points** - `fcc24c1a4` (fix)
3. **Task 2: persistence, the window, Immediate/Skip, registrant, exit flush, read-only, failures, golden/persist** - `34f1b316a` (feat)
4. **Task 3: the install group complete and every install-kind poll golden** - `3bb672115` (feat)
5. **Truncation log pinned to one line per appId and field** - `7597bcf26` (test)

**Plan metadata:** the docs commit that follows this file.

## Files Created/Modified

- `src-tauri/crates/gamelib-steamlib/` - the crate (`src/{lib,owner,entry,groups,persist}.rs`, `tests/{golden_poll_events,golden_persist,persist_window}.rs`, `tests/common/mod.rs`)
- `.../golden/persist/deltas.json`, `.../golden/poll_events/deltas.json` - the named delta `string-over-bound-truncated` and the cases it covers
- `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` - workspace member and path dependency
- `.github/workflows/rust-test.yml` - `-p gamelib-steamlib` on the test line, in the job name and in the comment list
- `src/backend/__tests__/cargoFeatures.test.ts` - `gamelib-steamlib` in `EXPECTED_LOCKFILE_CRATE_NAMES`
- `src-tauri/crates/gamelib-store/src/migrate/strip.rs` - code-point string bounds (below)

## Decisions Made

See `key-decisions` above. Two worth stating in prose: the registrant is released on a failed write because holding it would make every exit wait the full 3.5 s drain budget for a store that cannot be written, and the entries stay dirty so the next change or flush still retries; and `flush(bound)` runs the write on a helper thread so the bound is honoured even when the disk is the slow part.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan's premise] Entries are an IndexMap, not an `Obj` keyed by appId**
- **Found during:** Task 1 (reading `Obj::insert_js`)
- **Issue:** the plan holds entries "as an ordered `Obj` keyed by appId in insertion order". `insert_js` puts a new integer-like key into a sorted prefix, as a JS object does, and every Steam appId is integer-like, so a new game would be written in the middle of the array. The TS holds a `Map`.
- **Fix:** `IndexMap<String, Slot>` (`indexmap` is already locked via gamelib-store); each entry is still an ordered `Json::Obj` edited with `insert_js`.
- **Files modified:** `Cargo.toml`, `owner.rs`
- **Commit:** `0079bd838`

**2. [Rule 1 - Bug in the plan's premise] The string bound counts code points, so the helper is `clamp_code_points`**
- **Found during:** Task 2 (golden `persist--string-surrogate-pair-at-bound`)
- **Issue:** the plan truncates "to 4096 UTF-16 units" and names `clamp_utf16`. zod 4 counts code points; a path of 4096 code points and 4097 units is kept by the TS, and truncating by units would cut it and break byte compatibility.
- **Fix:** `entry::clamp_code_points` and `STRING_MAX_CODE_POINTS`, per the 89-05 note. No other plan references `clamp_utf16`.
- **Files modified:** `entry.rs`
- **Commit:** `34f1b316a`

**3. [Rule 1 - Bug] `gamelib-store` strip counted UTF-16 units**
- **Found during:** Task 2 (the same golden, through `strip_invalid_optional`)
- **Issue:** `migrate::strip::accepts` measured a string's `min`/`max` in UTF-16 units ("zod counts UTF-16 code units"), but zod 4.6.7 (`$ZodCheckMaxLength`, `$ZodCheckMinLength`) counts code points. The strip dropped a valid 4096-code-point path. Its own unit test had pinned the zod 3 behaviour.
- **Fix:** `s.chars().count()`; the test now asserts a 3-code-point (5-unit) string passes `max: 3` and a 4-code-point one fails. All 149 gamelib-store lib tests and its goldens pass. Only the migrations use `strip`.
- **Files modified:** `gamelib-store/src/migrate/strip.rs`
- **Commit:** `fcc24c1a4`

**4. [Rule 2 - Missing critical functionality] `golden/poll_events/deltas.json`**
- **Found during:** Task 3
- **Issue:** the plan names one delta file (`golden/persist/deltas.json`), but `edge-02` and `edge-07` of golden/poll_events also carry a 4200-character path the TS writes as it came, which Rust truncates by D-08.
- **Fix:** a second `deltas.json` naming the two cases; the replay checks them against an independent truncation reference and that the bytes differ.
- **Commit:** `3bb672115`

**5. [Rule 3 - Blocking] Summary lines printed past libtest capture**
- **Found during:** Task 2
- **Issue:** the plans' `<verify>` greps `golden persist: compared N floor M` from a plain `cargo test`, and `println!` of a passing test is captured.
- **Fix:** `common::report()` writes the line to the stdout handle directly, which libtest does not capture.
- **Commit:** `34f1b316a`

**6. [Rule 3 - Scope] Persist replay of two ops that belong to later plans**
- **Found during:** Task 2
- **Issue:** golden/persist is driven by `markNativeInstallStarted` (the resume group) and `refreshApply` (89-08), neither of which exists yet.
- **Fix:** `pollInstalled` is replayed through the real `install_set`; `refreshApply` is rebuilt from the recorded input (truncate, then `strip_invalid_optional`) and `markNativeInstallStarted` from the recorded post-state, both through the new `Owner::replace_entries` (with `Immediate` for the second, which pins that the breadcrumb is on disk before any flush). What is compared is always the entries and the bytes. 89-08 and the resume plan replace those two feeds with the real ops and keep the same goldens.
- **Commit:** `34f1b316a`

**7. [Rule 3 - Scope] The failing-store test injects a writer**
- **Found during:** Task 2
- **Issue:** the plan names a read-only directory on unix, which is not portable (CI runs three OS legs, and a root user bypasses the mode).
- **Fix:** `StoreHost::with_writer` fails the write with `PermissionDenied` on demand; the same code path, on every OS.
- **Commit:** `34f1b316a`

**Total deviations:** 7 auto-fixed (3 bugs, 1 missing functionality, 3 scope/blocking). **Impact:** the plan's truths hold. The owner is a plan-conformant crate; deviations 1 to 3 change what the plan wrote, in the direction the goldens require.

## Issues Encountered

None open. `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` are the known unrelated failures in `deferred-items.md`; neither was run or touched.

## Known Stubs

None. `Owner::emit`, `Owner::notify`, `replace_entries` and `set_synced_at` are real and exercised; the sink that calls them from the polls, and the refresh op that calls `replace_entries`, are the plans that follow (89-08 onward).

## Threat Flags

None. The crate adds no endpoint, auth path or file access of its own: it writes the two cache files through the existing `StoreHost`. Mitigations in the plan's register: T-89-08 (`clamp_entry` truncates and never rejects; a non-numeric size is 0 bytes; one log line per (appId, field)), T-89-09 (the registrant is held only while a write is pending and released on failure; the 0 ms flush test proves the bound), T-89-10 (log lines name an appId, a field or an error kind; `persist_window` asserts no path or value appears), T-89-SC (no new crate: `indexmap`, `tokio`, `tokio-util`, `serde_json`, `sha2` and `tempfile` were all already in `Cargo.lock`; the only lockfile name added is `gamelib-steamlib`).

## Verification

- `cargo test -p gamelib-steamlib`: 8 unit tests, `golden_persist` 1 (`compared 9 floor 9`), `golden_poll_events` 3 (`compared 31`), `persist_window` 10, all passing.
- `cargo clippy -p gamelib-steamlib --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamlib --check`: clean. `cargo test -p gamelib-store`: 149 lib tests and its integration tests pass.
- `pnpm exec jest --runTestsByPath src/backend/__tests__/cargoFeatures.test.ts`: 12 passed. `npx prettier --check .github/workflows/rust-test.yml src/backend/__tests__/cargoFeatures.test.ts`: clean (`--file-info` reports both as not ignored). The Rust, TOML and fixture files have no prettier parser or are ignored; `cargo fmt` covers the `.rs` files.
- Acceptance: `-p gamelib-steamlib` is on the `rust-test.yml` run line (once) and `"crates/gamelib-steamlib"` is a workspace member (once); `COALESCE_TRAILING_MS: u64 = 300` and `COALESCE_MAX_WAIT_MS: u64 = 2_000` are in `persist.rs`; `deltas.json` names `string-over-bound-truncated`; `groups.rs` holds the install-group property test; the absent-entry test shows no entry, no emit, no `steam_library` change and no write.

## Notes for the next plans

- Wire the polls and the shell to `Owner::open` (the `Handle` is the shell's tokio runtime) and give the exit drain `Owner::flush(<its share of ExitBudget::DEFAULT>)`. The registrant name is `steamlib-persist`.
- 89-08's Refresh apply calls `entry::clamp_entry` then `entry::strip_invalid_optional` (in that order, D-08) and `Owner::replace_entries`, then `Owner::set_synced_at(now)`. Replace the persist replay's `refreshApply` feed with the real op.
- The resume group's `markNativeInstallStarted` must use `PersistClass::Immediate`; golden `persist--breadcrumb-key-order` is the check that the keys land in `steamResumePending`, `steamResumeTargetSteamappsDir`, `steamResumeInstalldir`, `steamResumeInstalledAtStart` order.
- `crates/README.md` section 1's crate list does not name `gamelib-steamlib` yet; that is 89-21's README task.

## Next

Ready for 89-08.

## Self-Check: PASSED

All created files exist on disk (the crate's six source files, four test files and two `deltas.json`); the five commits (`0079bd838`, `fcc24c1a4`, `34f1b316a`, `3bb672115`, `7597bcf26`) are reachable from HEAD. The acceptance criteria were re-run after the last commit: `cargo test -p gamelib-steamlib` (all green, `compared 9 floor 9`, `compared 31`), clippy and fmt clean, `cargoFeatures.test.ts` 12 passed.
