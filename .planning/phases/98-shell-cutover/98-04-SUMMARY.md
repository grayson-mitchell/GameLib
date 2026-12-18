---
phase: 98-shell-cutover
plan: 04
subsystem: testing
tags: [rust, connectivity, golden-oracle, state-machine, gamelib-app, ci]

requires: []
provides:
  - "crate gamelib-app (new, Tauri-free leaf on serde and serde_json): connectivity::{ConnectivityStatus, ConnectivityPush, ProbeFailure, Event, Effect, LogLevel, Monitor}, Monitor::new(epoch: String), Monitor::handle(&mut self, Event) -> Vec<Effect>, Monitor::snapshot() -> ConnectivityPush, plus the consts PROBE_URLS, DEFAULT_RETRY_SECONDS, RETRY_TICK_MS, OFFLINE_WATCH_INTERVAL_MS, SOURCE_RENDERER"
  - "22 connectivity goldens recorded from the real createOnlineMonitor (21 replayed byte for byte, 1 delta), CASE_FLOOR 22, MANIFEST floor 22"
  - "the TS recorder src/backend/testUtils/onlineMonitorOracle (env flag GAMELIB_WRITE_CONNECTIVITY_GOLDEN)"
  - "gamelib-app in the workspace members, the rust-test.yml multi-crate step (name and -p) and the rustTestWorkflow pin"
affects: [98-09, 98-07, 98-08, 98-10, 98-11, 98-12]

cases: 22
case_floor: 22
deltas: [renderer-unknown-status-string]
public_api_for_98_09: "gamelib_app::connectivity::{Monitor, Event, Effect, ConnectivityStatus, ConnectivityPush, ProbeFailure, LogLevel, PROBE_URLS, OFFLINE_WATCH_INTERVAL_MS, SOURCE_RENDERER}"

actuals:
  tokens: 43500
  tasks: 2
  commits: 3
plan_head_before: ca0e32b31fefa863bfb22acfd9772708441ce5a4
plan_head_after: 283d76e5f9621f53b3ddc5f60174fde659576c00

tech-stack:
  added: []
  patterns:
    - "A pure Event -> Vec<Effect> machine: no clock, network or IPC; ids the machine hands out (round, timer) come back in the answering event, and a stale id is ignored, which is how a cancelled round's late answer and a cancelled countdown's late tick are dropped"
    - "Elapsed milliseconds arrive in the event, never read in the machine, so a replay is deterministic"
    - "A golden step records publishes, status changes, log lines, round start and abort counts, fresh checks started, whether the countdown is pending and the get-status reply; the replay derives every one of them from the effects and from snapshot()"
    - "A delta case is not replayed; the replay checks the difference stays true (the unknown status name is refused by the closed enum) and that such an input exists"

key-files:
  created:
    - src-tauri/crates/gamelib-app/Cargo.toml
    - src-tauri/crates/gamelib-app/src/lib.rs
    - src-tauri/crates/gamelib-app/src/connectivity.rs
    - src-tauri/crates/gamelib-app/tests/golden_connectivity.rs
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/connectivity/MANIFEST.json
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/connectivity/deltas.json
    - "src-tauri/crates/gamelib-app/tests/fixtures/golden/connectivity/<22 case>.json"
    - src/backend/testUtils/onlineMonitorOracle/harness.ts
    - src/backend/testUtils/onlineMonitorOracle/__tests__/onlineMonitorOracle.test.ts
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/README.md
    - .github/workflows/rust-test.yml
    - .prettierignore
    - meta/__tests__/rustTestWorkflow.test.ts

key-decisions:
  - "The machine's ids are handed out by the machine (StartRound { round }, ScheduleRetryTick { timer }) and echoed back by the shell; round n is the nth StartRound, which is the 1-based ordinal the goldens name"
  - "The shell arms the 15 s offline watch itself (OFFLINE_WATCH_INTERVAL_MS) and sends WatchTick; there is no ArmWatch effect, and every event but Start is ignored until Start has run (the TS registers its listeners in start())"
  - "get-connectivity-status is not an event: the shell answers with Monitor::snapshot(), which the goldens pin equal to the last publish"
  - "The backoff reset is exactly the TS's: a status other than check-online resets the wait to 5 (renderer online or offline, set-connectivity-online); a renderer check-online echo does not, and recheck only fires while online, where it was already reset"

patterns-established:
  - "Pure-logic crate for the shell cutover: gamelib-app holds the decisions, the shell handlers stay thin"

requirements-completed: [RET-01]

coverage:
  - id: D1
    description: "The connectivity state machine is a pure function of events to effects in a Tauri-free crate with no clock, network or IPC"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-app (5 unit tests, golden_connectivity replay of 21 cases and 1 delta, floor 22)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every golden case was recorded from the real createOnlineMonitor under a fake clock and scripted probes, and the Rust machine reproduces publishes, status changes and log lines; the replay refuses fewer than CASE_FLOOR cases"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "npx jest src/backend/testUtils/onlineMonitorOracle (compare mode, 25 tests) and golden_connectivity::every_connectivity_golden_replays"
        status: pass
    human_judgment: false
  - id: D3
    description: "The TS rules hold in Rust: first round at start, 5/10/15 s countdown publishing each second, cancel on leaving check-online with a cancelled round's late answer ignored, the backoff reset, and the 15 s watch only while online and one at a time"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "golden_connectivity cases failed-round-counts-down-5-then-round-2, second-failure-waits-10, backoff-grows-5-10-15-and-online-stops-it, renderer-*, set-connectivity-online-*, watch-*"
        status: pass
    human_judgment: false
  - id: D4
    description: "The crate's tests run in CI: gamelib-app is a workspace member and in the rust-test.yml -p list, and the workflow test pins the new step name"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "npx jest meta/__tests__/rustTestWorkflow.test.ts (49 tests across it and the oracle, 0 failed); grep -c gamelib-app rust-test.yml = 2"
        status: pass
    human_judgment: false

duration: 7 min
completed: 2026-12-18
---

# Phase 98 Plan 04: Connectivity state machine in gamelib-app Summary

**A pure, golden-pinned Rust port of the online monitor (`gamelib_app::connectivity::Monitor`, Event to Effect) in a new Tauri-free crate, replaying 21 goldens recorded from the real `createOnlineMonitor`, with its one deliberate difference (the closed status enum) recorded in `deltas.json`.**

## Performance

- **Duration:** about 7 minutes of tool time (start 00:36:02Z, end 00:42:44Z)
- **Tasks:** 2 (a tracer and the full machine)
- **Files:** 36 changed (22 goldens, the crate, the recorder, CI and docs)

## Accomplishments

- `gamelib-app` exists with serde and serde_json only (no `tauri`, no clock, no network, no task, timer or child process, so the Rust shutdown contract has nothing to hold here: the shell owns every timer and spawn). It is a workspace member and in the multi-crate `cargo test -p ... -p gamelib-app` CI step; `rustTestWorkflow.test.ts` pins the new step name in both forms.
- The recorder `onlineMonitorOracle/harness.ts` builds the real `createOnlineMonitor` over a fake clock, a scripted `head` and a scripted `freshOfflineCheck`, pins `Date` so a probe's elapsed time is the one the case names, and reads the log lines from the real logger through a bound transport (no `jest.mock`, so the DI jestMock ratchet is untouched). Write mode exists only behind `GAMELIB_WRITE_CONNECTIVITY_GOLDEN=1`; the default run compares.
- 22 cases: first round answered (200 and a 403), the 5 then 10 then 15 backoff, countdown cancel on renderer offline, cancelled-round late answer and late failure ignored, set-connectivity-online during a round, renderer check-online replacing a running round, the backoff reset and non-reset, recheck while online and while not online, the watch finding offline then recovering, finding online, failing open, skipping a beat while a check runs, doing nothing while not online, a result arriving after the status moved, the get-status reply, and the unknown status string.
- The Rust machine keeps every TS rule and the exact TS log wording (`Connectivity: <status> (<source>)`, `Pinging external endpoints`, `Connectivity probe answered by <host> (HTTP <code>, <n>ms)`, `Connectivity probe failed on every host (<host>: <reason> after <n>ms; ...)`, `Connectivity: periodic check failed: <error>`).

## Task Commits

1. **Task 1: tracer, one recorded case replayed by a new crate in CI** - `1427e04cb8` (feat)
2. **Task 2 RED: 22 goldens recorded, the replay fails** - `f57eaee828` (test)
3. **Task 2 GREEN: the full machine** - `283d76e5f9` (feat)

RED evidence (Task 2): before the machine was completed, `cargo test -p gamelib-app --test golden_connectivity` failed on `assertion left == right` at `backoff-grows-5-10-15-and-online-stops-it step 1: publishes` (left empty, right the retryIn 5 publish), a real assertion on the planned behaviour (a failed round must publish the countdown), not a build or fixture fault. The plan is `type: execute`, so the plan-level TDD gate does not apply and RED was not passed through `gsd_run check tdd-red-evidence` (cargo's report is not a supported format).

## Deviations from Plan

### Clarification of a plan truth (no code change)

**1. [Plan wording] "a renderer or recheck move resets the backoff"**
- **Found during:** Task 2, recording the real TS
- **Issue:** `setStatus` resets the wait to 5 only when the new status is not `check-online`. A renderer `check-online` echo during a countdown keeps the backoff (the next failed round waits 10), and `recheckConnectivity` moves to `check-online` too. The plan's truth text is loose.
- **Fix:** none needed in the machine; it reproduces the real TS. Both behaviours are recorded as goldens (`renderer-offline-resets-the-backoff`, `renderer-online-resets-the-backoff`, `renderer-check-online-keeps-the-backoff`). The recheck path cannot see a non-reset: it only fires while online, where the wait was already reset.
- **Files modified:** none beyond the goldens
- **Commit:** `f57eaee828`

### Shape choices within the plan's latitude

- `Effect::ScheduleRetryTick` carries a machine-issued `timer` id and `Event::RetryTick { timer }` echoes it (the plan left `round_or_timer id` open); a stale id is ignored.
- No watch-arming effect: the shell arms an interval of `OFFLINE_WATCH_INTERVAL_MS` and sends `WatchTick`. `get-connectivity-status` is `Monitor::snapshot()`, not an event.
- Added to the machine beyond the TS: events before `Start` and a second `Start` are ignored, and a `FreshCheckDone`, `FreshCheckFailed` or `RetryTick` with nothing outstanding is ignored. Covered by unit tests, not goldens (the TS has no equivalent).
- The harness creates no fake HOME profile: this monitor reads no file and spawns nothing, so there is nothing to isolate. `TZ=UTC` is not needed either (no timestamp is recorded). `Date` is pinned instead, which the elapsed times need.
- `[lib] doctest = false` in the crate so `cargo test` prints no empty doc-test run (the plan's `fails_when` reads "running 0 tests" as a failure).
- Task 1 was one commit (tracer) with the replay green on its first run, so it has no separate RED commit; Task 2 has the RED/GREEN pair.

**Total deviations:** 0 auto-fixed (1 plan-wording clarification, no code impact). **Impact:** none on the plan's outcome.

## Delta recorded

`renderer-unknown-status-string` (T-98-08): the TS stored any renderer string as the status (this case records `"banana"` published at seq 2 with no status-change event). Rust's `SetStatus` takes the closed enum, so an unknown string is refused before the machine; the manifest invalid vectors enforce it at the boundary in 98-09. The replay does not replay the case; it checks the enum refuses every out-of-set status in it and that at least one exists.

## Notes for 98-09 (wiring)

- Start with `Event::Start`; answer `get-connectivity-status` with `snapshot()`; map renderer `connectivity-changed` to `SetStatus { status, source: Some(SOURCE_RENDERER) }` (after refusing a string outside the three names) and `set-connectivity-online` to `SetStatus { Online, Some(SOURCE_RENDERER) }`.
- On `StartRound { round }` race `PROBE_URLS`; answer with `RoundAnswered` (any HTTP status, host name as the TS `new URL(url).host`, elapsed from the shell's own clock) or, when every host failed, `RoundFailed` with the failures in `PROBE_URLS` order. On `CancelRound` abort the requests; a late answer or failure for that round id is ignored by the machine anyway.
- Timers (the one-second countdown, the 15 s watch interval) and the fresh-check run through `gamelib-proc` / the `gamelib_core::shutdown` Registrant contract in the shell; they must be bounded and unref-equivalent (no timer may hold exit open). Log lines carry the `Connection` prefix.

## Issues Encountered

None. No flaky or host-dependent golden: the oracle test records the first case twice and asserts identical bytes.

## Known Stubs

None.

## Threat Flags

None. T-98-08 (renderer status string) is mitigated by the closed enum and recorded in `deltas.json`; T-98-09 holds: the goldens contain fixed public hostnames, a fixed epoch (`epoch-golden`), error-code words and scripted times only, with no profile data.

## Verification

- `npx jest src/backend/testUtils/onlineMonitorOracle src/backend/__tests__/onlineMonitor.test.ts meta/__tests__/rustTestWorkflow.test.ts`: 3 suites, 99 tests, 0 failed (compare mode)
- `cargo test -p gamelib-app`: 5 unit tests plus the replay (21 compared, 1 delta, floor 22), all ok; `cargo clippy -p gamelib-app --all-targets -- -D warnings` and `cargo fmt -p gamelib-app --check` clean
- `npx prettier --check` on the written TS, the workflow and the crates README passes; `prettier --file-info` reports the fixture JSON ignored; eslint and `tsc --noEmit` clean; `pnpm backend-di-ceilings` and `pnpm find-deadcode` pass
- Acceptance: `grep -c gamelib-app rust-test.yml` = 2, `"crates/gamelib-app"` in Cargo.toml = 1, the `.prettierignore` line = 1, goldens (excluding MANIFEST and deltas) = 22, `CASE_FLOOR` in the replay = 5 occurrences

## Self-Check: PASSED

Created files all present on disk; commits `1427e04cb8`, `f57eaee828` and `283d76e5f9` are ancestors of HEAD; `gsd_run check evaluation-scope --plan 98-04 --commits-only` resolves with the three commits.
