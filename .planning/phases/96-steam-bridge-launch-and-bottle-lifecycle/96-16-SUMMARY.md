---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 16
subsystem: steam-bridge
tags: [steam-bridge, helper, shutdown, exit-budget, real-binary-test, fake-home, rust]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: ProcHelperSpawner and SystemHelperClock (96-04, 96-13), ensure_spawned and the registry (96-04), steambridge_helper_ensure (96-15), TcpHelperProbe (96-07)
provides:
  - "tests/shutdown_helper.rs: the quit-drain proof for a live helper plus an in-flight ensure (D-07 helper half, T-96-38)"
  - "tests/helper_real.rs: the real-binary proof of the Rust spawn, LISTEN, READY, HELLO, two at once, identity-only and stop (D-02, D-51-01, D-51-03), isolated under a fake HOME (T-96-39)"
affects: [96-18 TS cutover (helper_real.rs replaces the real-binary half of helperIntegration.test.ts)]

actuals:
  tokens: 4990
  tasks: 2
  commits: 2
plan_head_before: 4971c5f95cb7656b85c1f512cef016012b4f6814
plan_head_after: fcfa6edf276e396b347684abef406f34e469336d
commits: 2

tech-stack:
  added: []
  patterns:
    - "A shutdown test binary holds one test (the global token cannot be reset) and drives the real spawner and clock over global(), the helper being a temp sh script that records its pid in its cwd"
    - "A real-binary test runs a copy of the binary inside its fake HOME so its command line is unique to the run and its pid is found without matching a helper GameLib itself runs"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/shutdown_helper.rs
    - src-tauri/crates/gamelib-steambridge/tests/helper_real.rs
  modified: []

key-decisions:
  - "The shutdown test uses the real ProcHelperSpawner and SystemHelperClock over global(): it proves the registrant, the group kill on the global token and the shutdown-aware READY wait together, not a stand-in for any of them"
  - "The real-helper test cannot read the helper's environment (ps eww shows none here), so isolation is proved by outcome: no helper's READY line may say init=ok, and the test never reads the real HOME"

patterns-established:
  - "Pid discovery for a Rust-spawned real child: ps -axo pid=,command= matched exactly against the unique copied program path plus argv"

requirements-completed: [STM-04]

duration: 25min
completed: 2026-12-10
---

# Phase 96 Plan 16: The helper's quit-drain and real-binary proofs Summary

Two integration tests: a quit with a live helper and a waiting ensure drains inside `ExitBudget::DEFAULT` leaving no registrant and no child, and the Rust spawn runs against the real compiled `steam-bridge-helper` under a disposable fake HOME.

## What was built

**Task 1, `tests/shutdown_helper.rs` (tracer, one test, unix).** A temp `#!/bin/sh` stand-in records its pid in its cwd, prints a LISTEN line only for appId 206060, then `exec sleep 600`. The first helper is spawned through `ensure_spawned` over a real `ProcHelperSpawner` and `SystemHelperClock` on `global()`, and its port (40123) reaches its entry. The second appId's `steambridge_helper_ensure` runs on its own thread through `ops::dispatch`, its helper never announcing a port. `global().drain(ExitBudget::DEFAULT.drain_budget())` then returns empty inside the bound, the ensure answers `steambridge:shutting-down`, a zero-budget drain finds neither `steambridge` nor `steambridge-helper` held, and `ps -p` finds neither pid. It passed on the first run and on five reruns (about 0.1 s each).

**Task 2, `tests/helper_real.rs` (macOS).** With the built helper (`GAMELIB_TEST_BRIDGE_HELPER` or `public/bin/<arch>/darwin/steam-bridge-helper`), copied into a 0700 fake HOME, and a `FakeHomeSpawner` appending the eight home variables to every spawn:
- appIds 206060 and 1284190 spawn side by side, report two different ports in 1024..65535 from their own LISTEN lines, and each state dir's `steam_appid.txt` holds its real appId;
- `TcpHelperProbe` answers `health_ok` and `auth_ok` with the per-spawn secret, and a wrong secret answers HEALTH and is refused at HELLO;
- each relayed LISTEN line carries `bridge helper [<appId>]: ` for its own appId, once;
- after a stop of 206060 its pid is gone within 2 s while the second helper still answers; an identity-only spawn for 206060 reports `appid=480 mode=identity-only` under `[206060]` and writes `480` to `206060/identity/steam_appid.txt`;
- every helper stopped: pids gone, `has_live()` false. A `StopAll` drop guard ends any helper if an assert panics first.

With no built helper it prints `helper_real: skipped: no built steam-bridge-helper at <path> (run pnpm build-steam-bridge)` and passes (checked with a nonexistent override); off macOS the file compiles to nothing. No stray helper process was left after repeated runs.

## Verification

- `cargo test -p gamelib-steambridge --test shutdown_helper`: 1 passed (plus 5 reruns).
- `cargo test -p gamelib-steambridge --test helper_real -- --nocapture`: 1 passed (plus 3 reruns), skip path printed with the override.
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings`: clean. `cargo fmt -p gamelib-steambridge --check`: clean.
- Acceptance greps: `ExitBudget::DEFAULT` 2, `#[test]` 1 in shutdown_helper.rs; `steam_appid.txt` 4, `helper_real: skipped` 1, `std::env::var("HOME")` 0 in helper_real.rs.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in my own first draft] Dropped an environment assertion that cannot work here**
- **Found during:** Task 2
- **Issue:** The first draft asserted `ps eww -p <pid>` shows `HOME=<fake home>`; `ps` prints no environment in this session, so the assertion failed for every process, including a plain `sleep`.
- **Fix:** Removed it. Isolation is proved by outcome instead: `wait_ready` asserts no helper's READY line says `init=ok`, and the fake HOME is the only home the helper is given. The plan's own acceptance (no read of the real HOME) holds.
- **Files modified:** `src-tauri/crates/gamelib-steambridge/tests/helper_real.rs`
- **Commit:** fcfa6edf27

Otherwise the plan executed as written. The tracer gate (re-run of the automated `<verify>`) passed before Task 2 began, with no `blocking-human` gate on the task.

## Known Stubs

None.

## Threat Flags

None. No new network surface, auth path or schema: the tests only spawn a child and connect to its loopback port (T-96-38 and T-96-39 mitigated as planned).

## Carry-forward

96-17 (carry-forward from 96-15, ensure-reply handling) is untouched by this plan. 96-18's TS conversion can drop the real-binary half of `helperIntegration.test.ts`: `helper_real.rs` covers the two-appId tracer and the identity-only LISTEN case. The remaining TS cases (unknown ordinal frame, authenticated direct-spawn round trips) are not ported here; the plan scoped this test to spawn, LISTEN, READY, HELLO, two at once and stop.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-steambridge/tests/shutdown_helper.rs
- FOUND: src-tauri/crates/gamelib-steambridge/tests/helper_real.rs
- FOUND: 812b2e7e00, fcfa6edf27
