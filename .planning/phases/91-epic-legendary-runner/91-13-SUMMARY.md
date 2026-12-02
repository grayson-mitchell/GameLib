---
phase: 91-epic-legendary-runner
plan: 13
subsystem: testing
tags: [legendary, epic, rust, runner, call-runner, library, install-info, refresh, update-check, cache-store, stub-binary, shutdown]

requires:
  - phase: 91-12
    provides: the Rust library readers, LibraryState and LegendaryCtx::log, golden/library
  - phase: 91-11
    provides: command.rs (the argv builder) and the transcript loaders
  - phase: 91-08
    provides: golden/library_runner (34 cases) and its seeds
  - phase: 88.2
    provides: gamelib_launch::runner::call_runner, run_abort, the abort and in-flight tables
provides:
  - "gamelib-legendary/src/runner.rs: LegendaryRunner (the one seam), CallRunnerSeam over call_runner on the shell's LaunchCtx, run_legendary, RunOptions, call_args, resolve_legendary_bin, the EpicStatus seam and LaunchEpicStatus over the launch crate's one Epic check"
  - "gamelib-legendary/src/stores.rs: the legendary_install_info and legendary_library cache stores through gamelib_info::cache_view (INSTALL_INFO, LIBRARY params, get/set)"
  - "library::{get_install_info, refresh, list_updateable} and disk/assets.rs (the installed-vs-assets comparison)"
  - "CLI-only ops legendary_get_install_info, legendary_refresh, legendary_list_updateable (trailing runner host argument); the CLI appends the host"
  - "testing.rs: ScriptedRunner, RunnerScriptStep, ScriptedEpicStatus, state_snapshot; tests/golden_library_runner.rs, runner_stub.rs, shutdown_stub.rs, tests/common"
affects: [91-14, 91-15, 91-16, 91-17, 91-19, 91.1]

actuals:
  tokens: 31000
  tasks: 3
  commits: 3
plan_head_before: 6cabba8be71de9378f8380cf1ac25e52b2398c17
plan_head_after: 8514f33393b2797ea928b9486a7a350429dcf715

tech-stack:
  added: []
  patterns:
    - "every legendary run is one trait, LegendaryRunner: production = call_runner over the shell's one LaunchCtx (SpawnClass::Helper, shared abort and in-flight tables), tests = a scripted runner; the crate spawns nothing any other way"
    - "a boxed-future seam (SeamFuture) instead of async-trait: runner and Epic status are trait objects on LegendaryCtx, replaceable only under the testing feature"
    - "the runner host (inherited env and PATH) is the op's trailing argument, appended by the shell or the CLI, never read by the crate"
    - "cache stores are read and written through CacheView with the TS lifespans; a write is per key with Origin::Rust, which makes the shell mirror the change to the sidecar"
    - "a held stub (meta hold:true) plus a spawn-count file makes join, observe and abort timing deterministic against the real runner"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/runner.rs
    - src-tauri/crates/gamelib-legendary/src/stores.rs
    - src-tauri/crates/gamelib-legendary/src/disk/assets.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs
    - src-tauri/crates/gamelib-legendary/tests/runner_stub.rs
    - src-tauri/crates/gamelib-legendary/tests/shutdown_stub.rs
    - src-tauri/crates/gamelib-legendary/tests/common/mod.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library_runner/deltas.json
    - .planning/todos/pending/2026-12-02-legendary-info-runs-four-times-for-a-manifest-less-answer.md
    - .planning/todos/pending/2026-12-02-legendary-refresh-reads-installed-json-twice.md
  modified:
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-legendary/src/disk/mod.rs
    - src-tauri/crates/gamelib-legendary/src/testing.rs
    - src-tauri/crates/gamelib-legendary/src/bin/legendary_stub.rs
    - src-tauri/crates/gamelib-legendary/Cargo.toml
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
    - src-tauri/crates/gamelib-legendary-cli/src/main.rs
    - src-tauri/Cargo.lock

key-decisions:
  - "get_install_info answers the TS thrown message (Failed to parse install info for <app> with: ..., wrapped once per retry level) as the op's error, with the JS engine's leaf (SyntaxError, TypeError) replaced by a fixed category (invalid-json, unexpected-shape); the chain's own text is the golden's"
  - "A log line names a file (installed.json, assets.json), never its path, and ends in a fixed category where the TS ended in a JS error object; the bare TypeError the refresh's loadAll logged is the bare category unexpected-shape (golden/library_runner/deltas.json)"
  - "run_legendary shortens the binary path to its file name in a failed run's error and stderr (reduce_in_text), as the launch crate's own Error running command line does, so a spawn failure never puts a path in a log"
  - "legendary_get_install_info refuses an app name that is empty or starts with '-' and a platform outside Win32/Windows/Mac as <op>:bad-args: legendary would read a leading dash as an option (Rule 2)"
  - "The process-wide shutdown token cannot be reset, so the run-ends-and-no-orphan test is its own binary (tests/shutdown_stub.rs); runner_stub.rs keeps the context-local shutdown test"
  - "legendary_launch_options still answers install-info-not-cached for an uncached title: wiring the install-info run into it changes golden_library's pinned behaviour and is not in this plan's file list"

patterns-established:
  - "Pattern: a plan that needs the real runner takes the stub as altLegendaryBin (global settings) and passes the case, the record file and the spawn file through the runner host's env"
  - "Pattern: the golden replay table (plan_of) ports the TS oracle's per-case options (script, epicOffline, online, cached info) the golden does not record"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/library_runner replays in Rust for refresh, getInstallInfo and listUpdateableGames: the call's result or thrown chain, every runner call (argv, runner, env, abort id, log message prefix, log writers, observes), the Epic status asks, the store writes, the log lines, the in-memory state (ordered JSON), the info run count and the abort ids"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs ('golden library_runner: compared 30 floor 30'; planted mismatches in a result, argv, abort id, env, observes, message prefix, a log text, level and prefix, a store write's value and key, state, the Epic asks, the retry count, a thrown text, the abort ids, a signed-out refresh's runner calls and a cached info's store writes all fail)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The production seam end to end: legendary_get_install_info spawns gamelib-legendary-stub as altLegendaryBin through the real call_runner, the stub's record shows the argv and LEGENDARY_CONFIG_PATH, the answer equals the real info transcript and the scripted replay's, lands in the store, and a second ask runs nothing"
    requirement: STO-01
    verification:
      - kind: integration
        ref: "tests/runner_stub.rs#get_install_info_runs_the_stub_through_the_production_seam and #the_scripted_replay_answers_what_the_stub_answers"
        status: pass
    human_judgment: false
  - id: D3
    description: "Spec-less edge (concurrency): a refresh and an update check share one spawn (neither observes), an observing run never joins an identical one, and the shell's abort-id forward ends a run in flight"
    verification:
      - kind: integration
        ref: "tests/runner_stub.rs#join_a_refresh_and_an_update_check_share_one_spawn and #join_an_observing_run_never_joins_an_identical_one"
        status: pass
    human_judgment: false
  - id: D4
    description: "T-91-29: an op holds its guarded registrant and answers inside the drain budget when the shutdown token fires; under the process-wide token a held run ends, every registrant is released in time and the stub pid no longer exists"
    verification:
      - kind: integration
        ref: "tests/runner_stub.rs#shutdown_an_op_answers_within_the_drain_budget_and_releases_its_registrant and tests/shutdown_stub.rs#shutdown_a_held_run_ends_with_the_token_and_leaves_no_orphan; cargo test -p gamelib-proc (orphan harness) passes"
        status: pass
    human_judgment: false
  - id: D5
    description: "Pitfall 3: a refresh with no user.json returns the default result without running anything and without asking Epic"
    verification:
      - kind: unit
        ref: "golden_library_runner.rs#a_planted_mismatch_in_the_other_facets_fails_the_replay (asserts the scripted runner's call list and the Epic ask count are empty)"
        status: pass
    human_judgment: false
  - id: D6
    description: "T-91-30: the install info and the library list are written per key through StoreHost with Origin::Rust, the origin the shell mirrors to the sidecar"
    verification: []
    human_judgment: true
    rationale: "The key-by-key write and its bytes are tested (CacheView through the host); that the running shell forwards a Rust-origin change on these two stores to the sidecar mirror is the shell's 85-17 path and is checked live in 91-19, not here."
  - id: D7
    description: "The first run of the real legendary binary through run_legendary (real argv acceptance, real exit and stderr) is not exercised: CI never runs the real legendary (D-28)"
    verification: []
    human_judgment: true
    rationale: "The stub replays real recorded transcripts and the argv is held to golden/argv, but a live legendary run through the crate is a live step owed to 91-19 or the phase's human UAT."

duration: "about 1 h 30 min (estimate; start time not recorded)"
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 13: The runner seam and the library reads that run legendary Summary

**One `LegendaryRunner` seam over the shared `call_runner` (so the TS abort registry reaches a Rust legendary run by its abort id), with `legendary_get_install_info`, `legendary_refresh` and `legendary_list_updateable` equal to the TypeScript for 30 recorded cases and proven once end to end, and for join, observe and shutdown, against the stub binary**

## Performance

- **Duration:** about 1 h 30 min (not timed at the start)
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)

## Accomplishments

- **The seam.** `runner::run_legendary` ports `runRunnerCommand`: the argv from `command.rs`, the binary from `resolve_runner_bin` (`altLegendaryBin` first, split into directory and file name like `splitPathAndName`), `LEGENDARY_CONFIG_PATH` unless snap, the caller's abort id, log message prefix, log targets and `observe`. `CallRunnerSeam` calls `call_runner` over the context's `Arc<LaunchCtx>`; the host arrives as the op's trailing argument. `grep -rn 'process::Command' src` prints nothing.
- **Reads.** `get_install_info` (cache with manifest answered without a run, `--offline` from the Epic check, three retries, the TS thrown chain, the store write), `refresh` (not-signed-in short circuit, `list --third-party`, reload, load all, `legendary_library` write) and `list_updateable` (online, signed-in and Epic guards, the run, then `disk::assets::check`), all through the Epic status seam and the `legendary_install_info`/`legendary_library` stores.
- **Replay.** `ScriptedRunner` records each call in the 91-06 normalised shape and answers from a transcript; `golden_library_runner.rs` replays all 30 cases that are this plan's (compared 30, floor 30), with planted-mismatch guards over every facet.
- **Stub proofs.** The tracer spawns `gamelib-legendary-stub` as `altLegendaryBin` over the real `info-json-installed` transcript; join (one spawn for refresh plus update check; two when one observes), shutdown (op answers inside the 3.5 s drain budget; under the global token the held stub is gone and every registrant is released) and abort all run against real child processes.

## Task Commits

1. **Task 1 (tracer): `legendary_get_install_info` through the production seam** - `126e6b54b`
2. **Task 2: refresh and the update check replay golden/library_runner through the scripted seam** - `1492cf28a`
3. **Task 3: join, observe and shutdown on the stub binary** - `8514f3339`

The tracer gate: `<verify>` (test, clippy, fmt) passed, `Tracer verified end-to-end - expanding`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The shutdown test that ends a real run is its own test binary**
- **Found during:** Task 3
- **Issue:** `SpecProcRunner` (the runner's spawn path) watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be reset: in `runner_stub.rs` it would make every later spawn of that process fail, order-dependently.
- **Fix:** `tests/shutdown_stub.rs` holds the one test that cancels the global token (op answers `:shutdown` inside the drain share, `drain` returns no held name, the stub pid is gone, a late op starts no work); `runner_stub.rs` keeps `shutdown_an_op_answers_within_the_drain_budget...` with a context-local `Shutdown`. The shared rig moved to `tests/common/mod.rs` (a file outside the plan's list). The plan's `-- join_ shutdown_` filter on `runner_stub` still finds 3 tests; `shutdown_stub` is run on its own.
- **Files modified:** tests/shutdown_stub.rs, tests/common/mod.rs, tests/runner_stub.rs
- **Commit:** `8514f3339`

**2. [Rule 3 - Blocking] The stub counts its spawns**
- **Found during:** Task 3
- **Issue:** the stub's record file is overwritten by every run, so "one spawn" could not be asserted, and a shutdown test needs the pid.
- **Fix:** optional `GAMELIB_LEGENDARY_STUB_SPAWNS`: the stub appends its pid to that file. The existing record behaviour is unchanged.
- **Files modified:** src/bin/legendary_stub.rs
- **Commit:** `126e6b54b`

**3. [Rule 2 - Missing critical functionality] The install-info op validates what reaches legendary's command line**
- **Found during:** Task 1
- **Issue:** the TS `LegendaryAppName` is a bare string, so a name starting with `-` would be read by legendary as an option, and `--platform` takes any text.
- **Fix:** `legendary_get_install_info` answers `<op>:bad-args` for an empty app name, one starting with `-` or containing a separator or NUL, and a platform outside `Win32|Windows|Mac` (the TS `LegendaryPlatform` enum).
- **Files modified:** src/lib.rs
- **Commit:** `126e6b54b`

**4. [Rule 1 - Plan fact wrong] `legendary_install_info` has a six-hour lifespan, not none**
- **Found during:** Task 1
- **Issue:** the plan says "no lifespan"; the TS passes `undefined`, which takes the `CacheStore` constructor default of 60 * 6 minutes (91-12's reader already used six hours).
- **Fix:** `stores::INSTALL_INFO` is 360 minutes with the default delete-on-expiry check; `LIBRARY` has none, as `null` says.
- **Commit:** `126e6b54b`

**5. [Scope] `compared` is 30, not the manifest's 34**
- **Found during:** Task 2
- **Issue:** the plan's acceptance says compared equals the manifest count, but 4 of the 34 cases are `changeGameInstallPath`, which 91-15 replays with the flows.
- **Fix:** the test asserts the manifest count is 34, the replayed cases are 30, the deferred ones are exactly the four `changegameinstallpath` ids, and prints `compared 30 floor 30` (the plan's `>=22` holds).
- **Commit:** `1492cf28a`

**6. [Process] Task 1's commit also carries the refresh and update-check code**
- **Issue:** `refresh` and `list_updateable` share `library.rs`, `lib.rs` and `disk/assets.rs` with the tracer's `get_install_info`, so the tracer commit holds all three ops' production code; Task 2's commit is the scripted runner and the replay that proves them.
- **Impact:** none on behaviour; the tracer gate ran on the whole.

**7. [Rule 3 - Blocking] Dev dependency `tokio-util = "0.7"`**
- The stub tests' fake Epic status page implements the engine's `Fetch` seam, whose `download` takes a `CancellationToken`. The package is already in the lockfile (gamelib-core, -engine); `Cargo.lock` gains one dependency line for this crate.

**Total deviations:** 7 (1 Rule 1, 1 Rule 2, 3 Rule 3, 2 scope/process). **Impact:** none on the plan's goal.

## Prohibition 1 differences (recorded in golden/library_runner/deltas.json)

- A log line the TS ended with a JS error object ends in `unreadable`, `invalid-json` or `unexpected-shape`; the update check's `Failed to parse games from <CONFIG>/installed.json with: ...` names `installed.json`, never the path; the refresh's `loadAll` failure (the TS logged the bare `TypeError: Cannot destructure ...`) logs `unexpected-shape`.
- The `getInstallInfo` thrown chain keeps its text; only the engine leaf is a fixed category.
- A failed run's error text carries the binary by its file name.

## Copied quirks (D-15), filed

- `2026-12-02-legendary-info-runs-four-times-for-a-manifest-less-answer.md` (four `info` runs, the error wrapped at every level).
- `2026-12-02-legendary-refresh-reads-installed-json-twice.md` (`refreshInstalled` inside `refreshLegendary` and again in `refresh`).

## Issues Encountered

- A mutation check (a wrong abort id) made the held aborted-run case wait forever; the scripted runner's hold now gives up after 20 s so a broken replay fails instead of hanging. Production code was restored byte for byte (`git diff` empty).

## Known Stubs

None. The one deliberate gap: `legendary_launch_options` still answers `install-info-not-cached` for a title with no cached install info (its runner path would call `get_install_info`, which exists now, but doing so changes behaviour golden_library pins and is outside this plan's files). Whoever ports the launch flow (91-16 or 91-17) can wire it.

## Threat Flags

None beyond the plan's threat model. New surface: the CLI's runner ops pass the process environment (with the eight profile variables dropped and `HOME` and `USERPROFILE` pointed at the fake home) to the legendary child, which the CLI's header says; it is a developer tool and never reads the real profile.

## Next Phase Readiness

91-14 (install and update) can use `runner::run_legendary` with `observe: true` and `library::get_install_info`; the stub rig (`tests/common`) and `ScriptedRunner` are in place, and the CLI appends the host for runner ops. The ops here are CLI-only until 91.1 gives them an app channel.

## Self-Check: PASSED

- Created files exist: runner.rs, stores.rs, disk/assets.rs, tests/golden_library_runner.rs, tests/runner_stub.rs, tests/shutdown_stub.rs, tests/common/mod.rs, golden/library_runner/deltas.json, the two todos.
- Commits `126e6b54b`, `1492cf28a`, `8514f3339` are ancestors of HEAD.
- Plan verification: `cargo test -p gamelib-legendary --features harness -p gamelib-legendary-cli` passes (all binaries), `cargo test -p gamelib-proc` passes, `cargo clippy ... -D warnings` and `cargo fmt --check` pass, `.planning/todos/todo-frontmatter-gate.py` passes (101 pending todos).
