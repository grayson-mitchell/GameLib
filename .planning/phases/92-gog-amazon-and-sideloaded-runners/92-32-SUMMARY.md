---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 32
subsystem: rust-port
tags: [rust, gog, launch, shutdown, comet, windows, test-rig, gap-closure, d-17]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-27 gamelib-gog tests/common: host_contexts, kill_pid, the zombie-aware pid_alive"
provides:
  - "launch_stub and shutdown_comet_stub run the host's own context (a Windows context and a windows build on a Windows host)"
  - "both end every held stub through common::kill_pid and read liveness through common::pid_alive"
  - "shutdown_comet_stub's failure message names the launch's answer, the instants, each process's state and the Gog log"
  - "shutdown_comet_stub classifies the launch's end by the token's state, not by select poll order"
affects: [92-36]

actuals:
  tokens: 1900   # chars/4 over the added lines of the net diff in src-tauri (7512 chars)
  tasks: 3
  # MEASURED: git rev-list --count 8fbc3593de..HEAD is 5: four are 92-32 commits; d3cd1fecfb belongs to quick-261211-9uv, not this plan.
  commits: 5
plan_head_before: 8fbc3593de83b3002a3a042c215d3f0c1e337442
plan_head_after: b36c9e7923f103056f08aad66b4df700b944a9e5

tech-stack:
  added: []
  patterns:
    - "A test that races a future against the token it also reacts to names the future's cause by reading the token when it finishes, never by which branch select! polled first"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
    - src-tauri/crates/gamelib-gog/tests/shutdown_comet_stub.rs

key-decisions:
  - "The exit-race failure was the test's classification, not production: the launch is meant to end on the shutdown token (the game wait returns Ended::Shutdown and leaves the game running; comet's alongside aborts comet), so its completion is a consequence of the cancel and select! poll order cannot say which came first"
  - "No CI round was spent: the cause is read from the code and the CI log's own lines (below); 92-36's run is the three-OS proof"

requirements-completed: [STO-02]
---

# Phase 92 Plan 32: Process proofs on the host's context, and the exit-race root cause Summary

launch_stub and shutdown_comet_stub now run a real host configuration on every OS and clean up after themselves, and the `answered` red in `shutdown_comet_stub` is fixed at its cause, which was in the test's race.

## Windows cause and fix (Tasks 1 and 2)

Both tests built a macOS context on every host. For a non-Windows context `call_runner` spawns `./gamelib-gog-stub.exe` with the runner folder as `current_dir`, and CreateProcessW resolves a relative program against the parent's directory, so every spawn on windows-latest failed with `The system cannot find the file specified`. Production never mixes the two (the shell builds the context from the host). Both tests now take `common::host_contexts()`, so a Windows host runs a Windows context with a `windows` build (no setup owed) and macOS and Linux keep the recorded Mac context. Local kills were replaced by `common::kill_pid` (taskkill on Windows) and liveness by the zombie-aware `common::pid_alive`. `tests/common/mod.rs` was not touched.

## The `answered` root cause (Task 3)

**Cause: the test classified the launch's end by `select!` poll order, and the launch itself ends on that same token.**

Production code, by design:

- `gamelib-launch/src/runner/call_runner.rs` `execute_game` (about lines 870-925) waits on `end::wait_end_observed(&entry, end, &token, ..)`. When the shutdown token fires it returns `Ended::Shutdown`, flushes, and answers `abort: Some(true)` with the game left running (its doc comment: "A run dropped by the shutdown token stops tailing and signals nothing, and the game keeps running").
- `gamelib-gog/src/launch/comet.rs` `Comet::alongside` (line 300) polls `game`, comet's run and `token.cancelled()` in a loop; on the token it aborts comet, and when `game` returns the launch calls `stop` (`Killing Comet!`).

So the launch's completion is a consequence of the cancel. The test raced `biased; token.cancelled() => "shutdown", launch => "answered"` inside one task. Whenever the cancel (from the `spawn_blocking` drain thread) lands between the token branch being polled (pending) and the launch's own token checks later in the same poll (the launch does synchronous work first: the capture tail's file reads, the record keeper), the launch sees the cancel, completes, and `select!` reports `answered`. Which label wins is then a window of the length of that work, not a property of the code under test.

Evidence, CI run 49218031543, macos-latest job (the ubuntu leg stopped earlier in the shell crate and never reached gamelib-gog; the "ubuntu-latest" attribution in 92-VERIFICATION came from run 49049417490, before the diagnostics existed):

- settled `answered` at 84.83 ms with the launch's own answer `Ok("launched=true rotated=true")`; drain began at 83.03 ms (1.8 ms earlier), game pid seen at 82.995 ms, comet's at 83.026 ms; `token cancelled: true` at the probe; game alive after the drain; comet gone.
- the Gog log reads `Abort command "gamelib-gog-stub ... --quit"` then `Killing Comet!` after `Launching Oracle Quest`. `Abort command` is `alongside`'s token branch, which is polled after `game`; `Killing Comet!` is `stop`, which runs only after `game` returned. Both ran, in that order, so the token was seen by `alongside` while `game` was still pending in one poll and by `game` in the next, all after the cancel and inside a poll that began before it. Every observable effect the test asserts (comet gone, game alive, settled inside the bound) held.
- Hypotheses (a) (the game ended on its own: it was alive after the drain, and its pid was live when the drain began) and (b) (a `cfg` branch by host OS on the launch path: `execute_game` and `alongside` have none) are excluded; (c) is the cause.

**Fix (test only, `fix(92-32)` b36c9e7923):** the launch branch of the race now reads `token.is_cancelled()` when the launch finishes: fired is `"shutdown"` (it ended because of the exit), not fired is `"answered"` (it ended on its own, which is the defect the test exists to catch; a held game never does). The token only moves from not fired to fired, so the reading cannot lie. The assertion is unchanged and still `assert_eq!(how, "shutdown", ..)`, with the comet-gone, game-survives, settled-in-the-bound and drain-bound assertions all kept; no ignore, no cfg gate, no widened bound. No production change, so no deviation from the Rust shutdown contract.

**Not reproduced locally.** `shutdown_comet_stub` passed 5 of 5 before the fix on macOS, and 60 of 60 runs of the pre-fix binary under ten CPU-burning loaders, so the window is narrow; the proof is the reasoning and the log above, and 92-36's CI run is the empirical check. CI diagnostic round used: none beyond the run the orchestrator had already pushed (49218031543).

## Verification

Five consecutive green runs of `shutdown_comet_stub`; `launch_stub` (7), `shutdown_stub`, `shutdown_install_stub` and `shutdown_repair_stub` green with the `tracer gog launch launched=true class=game` and `tracer gog hooks launch launched=true class=game` lines printed; `cargo fmt --check -p gamelib-gog` clean; the file has no ignore or OS gate.

`cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` stays red on the pre-existing `clippy::enum_variant_names` in `src/game/import.rs:47` (recorded in deferred-items.md under 92-27, not this plan's file). With `-A clippy::enum_variant_names` it is clean over everything this plan touched.

## Deviations from Plan

None - plan executed as written. The plan allowed a production fix at the cause; the cause was in the test, so none was made.

## Deferred Issues

CI run 49218031543 also fails `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` in the gamelib-shell crate (`src/steamlaunch_dispatch.rs:2320`, left `gamelibDelete: false`, right `true`) on both ubuntu and macos. It is outside this plan; recorded with the log evidence in `deferred-items.md`.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-gog/tests/launch_stub.rs, src-tauri/crates/gamelib-gog/tests/shutdown_comet_stub.rs
- FOUND commits: 62626b0869, 6cc3d03732, 348dcc047a, b36c9e7923
