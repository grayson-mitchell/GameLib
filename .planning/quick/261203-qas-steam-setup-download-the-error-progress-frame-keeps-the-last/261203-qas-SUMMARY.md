---
phase: quick-261203-qas
plan: 01
status: complete
subsystem: steam-setup-downloads
tags: [steam, setup-download, progress, golden, gamelib-steamsvc]
requires: []
provides:
  - "steamSetupDownloadProgress error frame carries the last running bytes and percent (Rust and TS)"
  - "client_setup golden: rule-derived error-percent delta with guard"
affects:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
  - src/backend/storeManagers/steam/setupDownloads.ts
tech-stack:
  added: []
  patterns:
    - "rule-derived golden delta (expectation derived from the recording by code, documented in deltas.json, pinned by a guard test)"
key-files:
  created:
    - .planning/todos/completed/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json
    - src/backend/storeManagers/steam/setupDownloads.ts
    - src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts
  deleted:
    - .planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
decisions:
  - "D-01: the error frame's percent is the percent of the last running frame sent by the same call (0 when only the opening running 0 0 frame went out; a tick with no usable total sends 0, and a later failure repeats it). done stays 100."
  - "D-02: no recorded case edited; client_setup--guided-download-fails replays as a documented delta derived by error_frame_keeps_last_percent, applied to every case; guard proves it changes that case alone, step 0's error frame percent alone. guided-darwin-download-fails is not a delta (its only running frame carried 0)."
  - "D-03: the TS side gets no golden (its oracle is retired); setupDownloads.test.ts carries the error-frame expectations."
metrics:
  duration: "~25 min"
  completed: 2026-12-03
actuals:
  tokens: 6300
  tasks: 3
  commits: 3
plan_head_before: 6f5ab15a8e61dfe5f4bd391751b053be16ae6c5c
plan_head_after: 11becf40093623f893eec1b92cd4776591b294dd
---

# Quick 261203-qas Plan 01: Steam setup download error frame keeps the last running percent Summary

The `steamSetupDownloadProgress` error frame of a failed Steam setup download now carries the bytes and the percent of the last running frame, in both Rust `ClientSetup::download_payload` (native installer) and TS `downloadSetupPayload` (CrossOver bottle). The golden change is a rule-derived delta with a guard. No renderer change was needed.

## Commits

| Task | Commit | Description |
|------|--------|-------------|
| 1 | `2b67c8f40` | fix: Rust `download_payload` keeps `last_percent`; golden replay rule `error_frame_keeps_last_percent`, `ERROR_PERCENT_DELTAS`, widened guard, `deltas.json` entry |
| 2 | `29680d89c` | fix: TS `downloadSetupPayload` keeps `lastPercent`; new error-frame jest test plus full-frame assertion on the no-progress failure |
| 3 | `11becf400` | docs: todo moved to `completed/` with a `## Resolution (2026-12-03)` section |

## Evidence (Windows, `-j 2`)

**Step 0 baselines (HEAD `6f5ab15a8`):**
- `cargo test -p gamelib-steamsvc --test golden_client_setup`: 3 passed, 0 failed, "golden client_setup: compared 23 floor 23".
- `cargo test -p gamelib-steamsvc --lib client_setup::`: 11 passed, 0 failed.
- `cargo test -p gamelib-steamsvc --no-fail-fast`: 171 passed, 0 failed.
- Jest (`setupDownloads.test.ts`, `setupModel.test.ts`, `steamSvcClientSetup.oracle.test.ts`): 3 suites, 16 tests passed.

**RED, Task 1:** with the rule, table, guard and delta in place, the guard test passed and the replay failed on exactly one line: `client_setup--guided-download-fails step 0: the emits were [...]`, the Rust's `error` frame at `"percent": Number(0)` against the expected `"percent": Number(25)`. No other case reported a problem.

**RED, Task 2:** `the error frame keeps the bytes and percent of the last running frame` failed (`- "percent": 25` / `+ "percent": 0`), 1 failed, 4 passed; the extended `emits error once and rethrows the same error` passed.

**After:**
- `golden_client_setup`: 3 passed, 0 failed, "compared 23 floor 23".
- Whole crate: 171 passed, 0 failed (unchanged count; the guard test was widened in place).
- `cargo fmt -p gamelib-steamsvc --check`: exit 0 (after one `cargo fmt` reflow of a `for` header in the guard test).
- `cargo +1.99.1 clippy -p gamelib-steamsvc --all-targets`: no warning naming gamelib-steamsvc.
- `grep -c last_percent client_setup.rs`: 3. `deltas.json` node check: exit 0 (3 keys, the new one names 261203-qas).
- Jest, 3 suites: 17 passed, 0 failed.
- `pnpm -s codecheck`: exit 0. `npx prettier --check` over the two TS files: "All matched files use Prettier code style!".
- `grep -c 'percent: lastPercent' setupDownloads.ts`: 1.
- No file under `src/frontend`, `src/common` or `src/preload` changed by a qas commit: exit 0.
- Under the goldens only `client_setup/deltas.json` changed: exit 0.
- `pnpm -s planning-gates`: 12/12 passed.

## Renderer finding (answers the todo's "check the renderer first")

The push has one subscriber, `src/frontend/state/SteamSetupDownloads.ts`, which folds every frame through `applySetupDownloadEvent` (`src/frontend/screens/DownloadManager/components/SetupDownloadItem/setupModel.ts`). That keeps a frame only when `state === 'running'` and deletes the kind's entry on any other state; `setupRowsInOrder` returns running rows only. No renderer code reads an error frame's `percent`, so the row never drew it and nothing relies on 0 meaning "no progress". `setupModel.test.ts` passes unchanged. The fix makes the wire contract consistent and has no visible effect.

## Deviations from Plan

**1. [Rule 3 - Blocking] Staging the todo deletion.** `git mv` already staged the `pending/` deletion, so `git add` on the old path failed with "pathspec did not match". I staged only the `completed/` path; the commit carries both the A and the D. Nothing else deviated.

The guard also asserts that the twin and error-percent tables don't overlap. This is a small extra check beyond the `<behavior>` list.

## Known Stubs

None.

## Notes

- `graphify update .` was started after Task 2. It was still running in the background when this summary was written, and its output is gitignored.
- The pre-existing line-ending changes (`boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx`) and the untracked `.planning/` items were left alone.

## Self-Check: PASSED

- FOUND: client_setup.rs, golden_client_setup.rs, deltas.json, setupDownloads.ts, setupDownloads.test.ts, completed todo; pending todo absent.
- FOUND commits: 2b67c8f40, 29680d89c, 11becf400.
