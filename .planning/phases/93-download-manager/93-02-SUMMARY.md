---
phase: 93-download-manager
plan: 02
subsystem: infra
tags: [rust, download-manager, store-host, tokio, ports]

requires:
  - phase: 85
    provides: gamelib-store StoreHost and ordered Json
provides:
  - "crate `gamelib-downloads` in the workspace and in the three-OS `cargo test` line"
  - "`store::DownloadStore` over the `store/download-manager` row"
  - "`element` accessors over ordered Json, including the `userPaused` flag"
  - "`finished::{upsert_finished, keep_known_runner_elements, prune_unknown_runners}`"
  - "`ports::{Runner, Host, Emitter, Clock, RunOutcome, BoxFuture}`"
  - "`handle::{DownloadsHandle, ActorEnds, Command, QueueSnapshot, QueueState}`"
affects: [93-07, 93-08, 93-09, 93-11, 93-12, 93-13, 93-16, 93-18]

actuals:
  tokens: 13356
  tasks: 2
  commits: 2
plan_head_before: 4060a94edbaf9a885a83553dc5deef04557aa956
plan_head_after: f7ee584adad9492086f8924ced1aebe1138659b7

tech-stack:
  added: []
  patterns:
    - "Queue elements stay `gamelib_store::json::Json`; free functions read and write single keys in place"
    - "Quit is a shared AtomicBool stored before the wake-up command is try_sent"

key-files:
  created:
    - src-tauri/crates/gamelib-downloads/Cargo.toml
    - src-tauri/crates/gamelib-downloads/src/lib.rs
    - src-tauri/crates/gamelib-downloads/src/store.rs
    - src-tauri/crates/gamelib-downloads/src/element.rs
    - src-tauri/crates/gamelib-downloads/src/finished.rs
    - src-tauri/crates/gamelib-downloads/src/ports.rs
    - src-tauri/crates/gamelib-downloads/src/handle.rs
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src/backend/__tests__/cargoFeatures.test.ts
    - .github/workflows/rust-test.yml

key-decisions:
  - "`upsert_finished` matches on `appName` alone, as the TS does (D-11 parity); the plan's behaviour line said appName+runner"
  - "A handle is built with `DownloadsHandle::channel(capacity, initial)`, which also returns the actor's `ActorEnds` (receiver, snapshot sender, the shared quitting flag)"
  - "`RunOutcome.error` is `Option<RunError {message, action}>`, so the Steam `signIn` affordance survives the port"

requirements-completed: []

coverage:
  - id: D1
    description: "DownloadStore loads and saves queue and finished with unknown keys and their positions intact; removal writes remove then set"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-downloads store::"
        status: pass
    human_judgment: false
  - id: D2
    description: "Element accessors, finished-list upsert and unknown-runner prune with the TS warning text"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-downloads (element::, finished::)"
        status: pass
    human_judgment: false
  - id: D3
    description: "DownloadsHandle answers snapshots without the actor and marks a quit synchronously with a full channel"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-downloads handle::"
        status: pass
    human_judgment: false
  - id: D4
    description: "The crate name is in the lockfile gate and on the CI multi-crate test line"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/cargoFeatures.test.ts (25 tests)"
        status: pass
      - kind: other
        ref: "grep -c -- '-p gamelib-downloads' .github/workflows/rust-test.yml = 1"
        status: pass
    human_judgment: false

duration: ~15min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 02: gamelib-downloads crate Summary

**Tauri-free `gamelib-downloads` crate with the download-manager store row over StoreHost, TS-parity finished-list rules, the port traits and a `DownloadsHandle` whose quit flag is set synchronously.**

## Performance

- **Tasks:** 2
- **Files:** 7 created, 4 modified
- **Tests:** 32 Rust unit tests, 25 jest tests in `cargoFeatures.test.ts`

## Task Commits

1. **Task 1: crate, store layer, lockfile gate, CI line** - `0a08c344df` (feat)
2. **Task 2: element accessors, finished rules, ports, handle** - `f7ee584ada` (feat)

## Deviations from Plan

**1. [Rule 1 - Parity] `upsert_finished` keys on `appName` only**
- **Found during:** Task 2
- **Issue:** The behaviour line says "replaces a same appName+runner entry". The TS `upsertFinished` compares `params.appName` only, and both the plan's truth and D-11 require TS parity (93-01 records the golden from it).
- **Fix:** Ported the TS key, pinned by `the_match_is_on_the_app_name_alone_as_in_the_ts`.
- **Committed in:** `f7ee584ada`

**2. [Brief override] Cargo target directory**
- The plan's `<verify>` exports `CARGO_TARGET_DIR=../GameLib-gate-target`. The executor brief requires the worktree's own default target dir, so the same commands ran without the override.

**Total deviations:** 2. No scope change.

## Issues Encountered

None. A remove-then-set moves `queue` behind the store's envelope key in the file, so the byte-for-byte test compares a save into a fresh file.

## Next Phase Readiness

- The actor (93-11) takes `ActorEnds` from `DownloadsHandle::channel`; 93-07 adds `Runner::abortable` to `ports.rs`.
- After the 93-01 finished golden has landed, D-11 calls for a decision on the appName-only upsert key (two stores sharing an app name share one history entry) and, if fixed, its own commit with a golden delta.
- `src-tauri/crates/README.md` section 1's crate list does not name `gamelib-downloads` yet (outside this plan's files).

## Self-Check: PASSED

- All seven crate files exist; commits `0a08c344df` and `f7ee584ada` are ancestors of HEAD.
- `cargo test -p gamelib-downloads` 32 passed, `cargo fmt --check -p gamelib-downloads` clean, clippy clean, cargoFeatures jest 25 passed, scoped prettier clean.
- All eight acceptance-criteria greps match their expected counts.
