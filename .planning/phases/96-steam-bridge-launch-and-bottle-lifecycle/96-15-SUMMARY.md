---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 15
subsystem: steam-bridge
tags: [steam-bridge, rustinvoke, helper-ensure, other-session, play-here, rust, tauri-shell]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: helper::ops ensure_guarded and ready_error_word, the production helper context (96-13); kick_other_session and LaunchGuard (96-10); ensure_for_launch (96-07); the helper_ready and other_session goldens (96-12, 96-11)
provides:
  - "steambridge_helper_ensure (RUST_STEAMBRIDGE_HELPER_ENSURE, in LONG_RUST_CHANNELS): a bridged Play's helper readiness, answers { status, ready, port?, secret?, error? }"
  - "steambridge_other_session (RUST_STEAMBRIDGE_OTHER_SESSION): one fresh guard reading, { kind: 'playing' | 'clear' | 'unknown' }"
  - "steambridge_play_here (RUST_STEAMBRIDGE_PLAY_HERE): the kick, { ok: true, outcome } | { ok: false, reason }; the crate's only caller of kick_other_session"
  - "helper/ops.rs: HELPER_ENSURE_OP, OTHER_SESSION_OP, PLAY_HERE_OP, HelperEnsureArgs, AppIdArgs, ensure_op, other_session_op, play_here_op"
  - "ops.rs OPS with thirteen ops; channel pins at 259"
affects: [96-17 TS cutover (first TS caller of the three channels), 97 DRM-mode launch (calls steambridge_other_session), 98 steamPlayHere registration (calls steambridge_play_here)]

actuals:
  tokens: 8300
  tasks: 3
  commits: 3
plan_head_before: f3b11eee7b0a6b398a64c51017242b060a11bd7d
plan_head_after: 994872fb615876abdbe441c9314b3740c2eafe1e
commits: 3

tech-stack:
  added: []
  patterns:
    - "A renderer-supplied digit rule is zod's (steamlibAppId refine) at the sidecar and the crate's again before any run, because genIpcContract supports no pattern keyword"
    - "A single-caller security property is pinned by a crate source test that walks src/, strips comments and the test module, and counts the names"

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steambridge/src/helper/ops.rs
    - src-tauri/crates/gamelib-steambridge/src/ops.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/sidecar/sidecarRpc.ts
    - src/backend/__tests__/dialogOptionForwarding.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts

key-decisions:
  - "ensure_op checks in order: strict decode and the UTF-16 bound, helper context (not-ready), platform (not-macos), shutdown (shutting-down), then ensure_guarded; a ReadyError answers ready_error_word"
  - "play_here_op answers a bad appId as Ok({ ok: false, reason: 'bad-app-id' }) rather than an Err, matching the TS Play-here shape, and it does so before the helper context is looked up"
  - "steambridge_other_session and steambridge_play_here stay on the default 60 s ceiling; only the ensure is long"

patterns-established:
  - "Task-by-task commit splitting of one contract edit: the second and third channels were added to the contract only in their own task, so each commit's generated ipc_contract.rs matches its own TS"

requirements-completed: [STM-04]

duration: 25min
completed: 2026-12-10
---

# Phase 96 Plan 15: The helper on the wire, second half Summary

**steambridge_helper_ensure, steambridge_other_session and steambridge_play_here are Rust channels with strict decodes, the ensure on the 10 minute ceiling and the kick reachable from one place only; the pins move 256 -> 259.**

## Performance

- **Duration:** about 25 min
- **Tasks:** 3 of 3
- **Files modified:** 11

## Accomplishments

- A bridged Play's helper readiness is one Rust op: `ensure_op` runs `ensure_guarded` (a fresh `LaunchGuard` per call) and answers the TS ensure shape; off macOS it answers `steambridge_helper_ensure:not-macos` with nothing spawned; once shutdown began, or if it begins mid-wait, `steambridge:shutting-down`; a refused spawn answers its own `helper:*` word.
- The DRM-mode check's guard reading and the Play-here kick are Rust ops. `play_here_op` re-checks 1 to 10 digits before any run and is the only caller of `kick_other_session` outside `other_session.rs`, pinned by a crate source test (T-96-36).
- `RUST_STEAMBRIDGE_HELPER_ENSURE` is in `LONG_RUST_CHANNELS`; the other two stay on the default ceiling, and `dialogOptionForwarding.test.ts` asserts each class.

## Task Commits

1. **Task 1: tracer, steambridge_helper_ensure** - `5904698022` (feat)
2. **Task 2: steambridge_other_session and steambridge_play_here** - `0294319e9f` (feat)
3. **Task 3: the long ceiling for the ensure and the pins** - `994872fb61` (feat)

## Verification

- `pnpm check:ipc-contract` clean; `cargo test -p gamelib-steambridge` all green (455 lib tests plus the goldens); `cargo test --bin gamelib-shell steambridge` 47 passed; `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings` clean; `cargo fmt` and `rustfmt --check` clean for the crate and the two shell files; `pnpm codecheck` clean; the four jest suites (760 tests) pass; prettier clean on every TS file touched.
- The tracer's `<verify>` was re-run end to end after the first commit; its jest pins were expected to fail until Task 3 and the Task 3 run is green.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The Play-here appId schema uses `steamlibAppId`, not `z.string().regex(...)`**
- **Found during:** Task 2 (`pnpm gen:ipc-contract`)
- **Issue:** `genIpcContract` fails on a `pattern` keyword (`unsupported JSON Schema keyword "pattern"`), so the plan's `z.string().regex(/^\d{1,10}$/)` cannot be generated.
- **Fix:** used the file's existing `steamlibAppId` (a `.refine` with the same `^\d{1,10}$` test, which the generator sees as a plain string). zod still refuses a bad id at the sidecar boundary; the shell's generated decode no longer does, so the crate's own digit check (before any run, before the helper context lookup) is what answers `{ ok: false, reason: 'bad-app-id' }`. The shell test and the crate tests cover that arm. The mitigation T-96-35 (zod at the sidecar, strict decode in the shell, digit rule in the crate) holds in the same three places, with the shell's strict decode covering shape and the crate covering digits.
- **Files modified:** `src/common/types/ipc/rustInvoke.ts`, `src-tauri/src/steambridge_dispatch.rs` (test)
- **Commit:** `0294319e9f`

**Total deviations:** 1 auto-fixed (Rule 3). **Impact:** none on behaviour; a bad id reaches the crate and is refused there instead of in the shell decode.

## Issues Encountered

- `a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight` (96-13's pin-resolve share test) failed once in a full filtered shell run and passed on three reruns. Logged in `deferred-items.md`; not touched.
- The plan's `ipcSchemaSnapshot.json` is regenerated by `gen:ipc-contract` but is not a tracked change (the Rust-invoke tuples are not part of it), so no diff exists for it.

## Known Stubs

None.

## Threat Flags

None. The three channels are the ones the plan's threat model covers (T-96-34 to T-96-37): the ensure answer's `secret` is never logged (`run_op` logs the channel and one word), the Play-here appId is bounded three times, the kick has one caller, and every wait inside the ensure is bounded and ends on shutdown.

## Carry-forward for 96-17

- The TS caller must narrow the ensure reply's `secret` to 64 lowercase hex and never log it (T-96-34); the `secret` member is dropped when 96.2 moves the cfg write into Rust.
- The ensure's TS caller sends `offline` as the Play's own connectivity reading.

## Next Phase Readiness

Every helper operation a TS caller makes now has a Rust channel; 96-17 can move the callers.

## Self-Check: PASSED
