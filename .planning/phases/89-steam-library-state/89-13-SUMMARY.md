---
phase: 89-steam-library-state
plan: 13
subsystem: steam-library-state
tags: [rust, shell, owner, lifecycle, shutdown-contract, exit-drain, mirror, steam]
status: complete

requires:
  - phase: 89-07
    provides: the owner, persistence, the steamlib-persist registrant and Owner::flush
  - phase: 89-11
    provides: OwnerHost::send_frame and report_known_fix
  - phase: 89-12
    provides: the mirror protocol, Owner::resend_full, dispatch::facade::install
provides:
  - "src-tauri/src/steamlib_dispatch.rs: ShellSteamLibHost, install_steamlib_owner, on_sidecar_ready_steamlib, steamlib_exit_flush, plus open_and_install (the body the boot path and its tests share)"
  - "main.rs: install_steamlib_owner before install_steampoll_host, and the `steamlib` exit drain (hold_exit_drain_open on overrun)"
  - "sidecar.rs: the READY branch calls on_sidecar_ready_steamlib beside on_sidecar_ready_steampoll"
  - "gamelib-steamlib: Owner::open_read_only, an owner that serves an empty library from memory and writes nothing, for a library file that is not a readable store"
  - "steampoll_dispatch.rs: show_translated_notification, the one notify renderer both hosts use"
affects: [89-14, 89-15, 89-19, 89-20]

actuals:
  tokens: 9500
  tasks: 3
  commits: 3
plan_head_before: af3264d5f1e3bd9559174a62f23df3b988695a36
plan_head_after: f825a770f4157e4263d183f7b42e6126b1e59438

tech-stack:
  added: []
  patterns:
    - "one body (open_and_install) is both the boot path and the test path; the boot fn only builds the host and passes global() where a test passes Shutdown::new()"
    - "an owner over an unreadable file opens on a scratch location behind an inert Persist that declines every write, so the real file is never opened for writing and no metadata store is opened"
    - "a known-fix report is gated on the shareDetectedFixes setting read fresh at each report, then handed to the knownfix crate inside the steampoll runtime's context (the owner's effect thread is on no runtime)"
    - "the steamlib drain is the other drains' shape: take the bound, flush, hold_exit_drain_open on overrun, hold no registrant of its own"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/tests/read_only.rs
  modified:
    - src-tauri/src/steamlib_dispatch.rs
    - src-tauri/src/main.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/src/steampoll_dispatch.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/persist.rs
    - src/backend/__tests__/tauriShellSource.test.ts
    - .planning/STATE.md

key-decisions:
  - "A library file that is not a readable store opens through Owner::open_read_only: scratch stores behind an inert Persist, not the real file in some read-only mode, because the store host only gives a cache a StartEmpty outcome (which would write over it on the first change)"
  - "Any open error, not only InvalidData, falls back to the read-only owner: it writes nothing, so it is safe, and the steamlib channels keep answering instead of {op}:no-owner"
  - "The READY test asserts exactly one full frame after the owner's own queue is idle and cleared, so an open-time frame cannot be miscounted"
  - "The 0 ms drain test parks the write with a gated StoreHost writer rather than racing a real fsync, so the overrun is deterministic"

patterns-established:
  - "Owner effects reach the shell through ShellSteamLibHost; the host logs counts and kinds only (T-28-04)"

requirements-completed: [STM-01]

duration: 40min
completed: 2026-11-29
---

# Phase 89 Plan 13: The owner in the shell Summary

**The shell opens the Steam library owner at boot on the process's store host, sends its frames to the sidecar, resends one full mirror frame on every sidecar READY, and flushes its last write inside the shared exit budget; a corrupt library file opens an empty owner that never writes.**

## Performance

- **Duration:** about 40 min (start time was not recorded; estimated from the session)
- **Tasks:** 3 of 3
- **Files:** 9 (1 created, 8 modified)

## Accomplishments

- **Tracer (Task 1).** `install_steamlib_owner` runs in `run_setup` before `install_steampoll_host`. It opens the owner on `store_boot::host()`, the userData path and the steampoll runtime (a multi-thread one, which `steamlib_reconcile` needs), installs the facade, and logs entry count and rev only. `ShellSteamLibHost` implements `OwnerHost`: `emit_frontend` through `TauriFrontendEmitter`, `notify` through the same renderer the poll host uses, `send_frame` through `send_frame_to_sidecar`, `report_known_fix` through gamelib-knownfix's `report_detected_fix` and gated on `shareDetectedFixes`. The sidecar READY branch calls `on_sidecar_ready_steamlib`, which queues one full frame; the outbox replay in `on_sidecar_ready_steampoll` is untouched and stays until 89-14.
- **Exit drain and corrupt store (Task 2).** `steamlib_exit_flush(bound)` calls `Owner::flush(bound)` and answers `true` only when the write did not land in the bound. The `steamlib` drain in `handle_exit` holds itself open on overrun like the others and holds no registrant of its own (the owner holds `steamlib-persist` while a write is pending). A `steam_library` file that is not a JSON object opens an empty, read-only owner. tauriShellSource.test.ts pins the drain, its place before the children stage, the install order and the READY call.
- **The window (Task 3).** STATE.md Blockers/Concerns carries the A11 line; this SUMMARY states it below.

## Verification

| Check | Result |
| --- | --- |
| `cargo test --bin gamelib-shell steamlib_dispatch` | 7 passed |
| `cargo test --bin gamelib-shell` (whole shell) | 1072 passed, 0 failed, 2 ignored |
| `cargo test -p gamelib-steamlib` | all suites green, including the 2 new `read_only` tests |
| `cargo clippy -p gamelib-steamlib --all-targets -- -D warnings` | clean |
| `cargo clippy --bin gamelib-shell -- -D warnings` | the 12 pre-existing errors only; none in steamlib_dispatch.rs, steampoll_dispatch.rs, main.rs lines I touched or sidecar.rs (checked by file) |
| `rustfmt --check` on steamlib_dispatch.rs, steampoll_dispatch.rs, sidecar.rs, main.rs and the crate | clean (`cargo fmt --check` from src-tauri still fails on the generated ipc_contract.rs only; I left that file untouched) |
| `jest tauriShellSource.test.ts` | 302 passed |
| `prettier --check tauriShellSource.test.ts` | clean (the file is not ignored: `--file-info` reported a typescript parser) |
| Task 3 STATE.md awk/grep gate | exactly 1 line |

Acceptance: `install_steamlib_owner(app.handle());` appears once in main.rs, ahead of `install_steampoll_host`; `"steamlib"` appears once in main.rs; the READY test sees one full frame and a second READY one more; the 0 ms flush test returns in under a second and reports the overrun; the corrupt-store test asserts the file bytes are unchanged and `persist_writes() == 0`.

## No-live-run window (A11)

**Open since 89-13, closes in 89-20.** From this plan until 89-20 the Rust owner and the not yet converted TS writers both hold Steam library state, and until 89-20 some TS readers still read the TS store cell. The app is therefore not live-run and no build is shipped (D-14: no live gate in 89). CI and every test stay green throughout. What keeps it safe in the meantime: the polls still reach the TS handler through the Phase 80 outbox, no TS caller uses a `steamlib_*` channel yet, the sidecar has no `steamLibraryChanged` listener until 89-15 (a resent frame is not applied there), and the only store write the owner can make on its own is the idempotent open-time art-URL rewrite the TS init also applies (89-09). 89-19 removes the last TS writer and 89-20 the last TS store reader; 89-20 states the window closed and resolves the STATE.md line.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] A read-only owner in gamelib-steamlib**
- **Found during:** Task 2
- **Issue:** the must-have truth wants a non-object steam_library to open as an empty read-only owner that never overwrites the file. `Owner::open` answers `InvalidData` for it (strict `open_cache`), and the store host's non-strict path gives a cache `StartEmpty`, which would write over the file on the first change. Nothing in the crate could serve memory without a store.
- **Fix:** `Persist::open_inert` (scratch stores, no metadata store, every write declined) and `Owner::open_read_only`; the shell falls back to it on any open error. Two crate tests (`tests/read_only.rs`) pin the refusal and the unchanged bytes.
- **Files modified:** src-tauri/crates/gamelib-steamlib/src/owner.rs, persist.rs, tests/read_only.rs (outside the plan's files_modified)
- **Commit:** c113b8658

**2. [Rule 3 - Blocking] One notify renderer for both hosts**
- **Found during:** Task 1
- **Issue:** `ShellSteamLibHost::notify` has to render "the way `ShellPollHost::notify` renders", and that body was inline in `ShellPollHost`.
- **Fix:** moved it unchanged into `show_translated_notification` in steampoll_dispatch.rs; both hosts call it.
- **Files modified:** src-tauri/src/steampoll_dispatch.rs
- **Commit:** da771d594

**3. [Task split] The exit drain landed in Task 1's commit**
- `steamlib_exit_flush`, the drain in main.rs and the corrupt-store and flush tests are in da771d594 with the tracer, not in Task 2's commit. Without the drain wired, `steamlib_exit_flush` is dead code and the tracer's own `clippy -D warnings` gate would fail. Task 2's commit (f825a770f) carries the tauriShellSource.test.ts pins.

**4. [Verify command] `cargo clippy ... -D warnings && cargo fmt --check` cannot pass as written**
- Both fail at HEAD for reasons that are not this plan's (the 12 clippy errors and the generated ipc_contract.rs). I ran clippy and rustfmt over my own files explicitly and they are clean. Running `cargo fmt -p gamelib-shell` rewrote ipc_contract.rs once; I reverted it.

**Total deviations:** 4 (1 Rule 2, 1 Rule 3, 2 process notes). **Impact:** none on behaviour; the crate change is additive and `Owner::open` is unchanged.

## Issues Encountered

None open. `cargo test -p gamelib-steamlib` and a second `cargo` run were slow enough to be moved to the background; both finished green.

## Known Stubs

None.

## Threat Flags

None. The only outbound path (the known-fix POST) already existed in gamelib-knownfix and is gated here on `shareDetectedFixes`, then again inside the crate.

## Threat model

- **T-89-23** (exit held by the flush): mitigated. The drain takes the bound `run_exit` hands it and holds open only on overrun; the 0 ms test returns without blocking and reports the overrun.
- **T-89-24** (two owners, 89-13 to 89-20): accepted as planned, recorded above and in STATE.md.
- **T-89-38** (corrupt file overwritten): mitigated; shell and crate tests assert the bytes are unchanged and no write happened.
- **T-89-SC**: no package installed.

## Self-Check: PASSED

- Created/modified files exist: steamlib_dispatch.rs, main.rs, sidecar.rs, steampoll_dispatch.rs, owner.rs, persist.rs, tests/read_only.rs, tauriShellSource.test.ts: FOUND
- Commits c113b8658, da771d594, f825a770f: FOUND (3 commits since af3264d5f)
