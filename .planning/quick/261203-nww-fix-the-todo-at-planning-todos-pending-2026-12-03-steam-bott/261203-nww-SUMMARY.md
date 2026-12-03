---
phase: quick-261203-nww
plan: 01
status: complete
subsystem: steam-bottle-provisioning
tags: [steam, crossover, bottle, download, quick-batch-261203-nwu]
requires: []
provides:
  - "createSetupPayloadMemory / SetupPayloadMemory.fetchWhole (per-boot whole-download memory)"
  - "SteamLaunchRuntime.setupPayload"
affects:
  - src/backend/storeManagers/steam/provisionBottle.ts (step 5)
tech-stack:
  added: []
  patterns:
    - "per-boot create*() closure on SteamLaunchRuntime (no module state), promise-chain lock"
key-files:
  created:
    - src/backend/storeManagers/steam/setupPayloadMemory.ts
    - src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts
    - .planning/todos/completed/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
  modified:
    - src/backend/storeManagers/steam/steamLaunchRuntime.ts
    - src/backend/storeManagers/steam/__tests__/steamLaunchRuntime.test.ts
    - src/backend/storeManagers/steam/provisionBottle.ts
    - src/backend/storeManagers/steam/__tests__/provisionBottle.test.ts
    - src/backend/storeManagers/steam/setupDownloads.ts
  deleted:
    - .planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
decisions:
  - "Bottle provisioning runs only a SteamSetup.exe this boot downloaded whole (rule of 261203-7fy, model ClientSetup::fetch_payload); the size memory lives on SteamLaunchRuntime.setupPayload, deleted by the Phase 96 Rust port"
metrics:
  duration: ~35 min
  completed: 2026-12-03
actuals:
  tokens: 7615
  tasks: 3
  commits: 3
plan_head_before: bd5e8418befbe5e8572640959b71eb63e1c33d38
plan_head_after: a4b46f797b64af5329e7c13679a219e7a938893c
---

# Quick 261203-nww Plan 01: Bottle SteamSetup.exe whole-download memory Summary

`provisionBottle` step (5) no longer runs a `SteamSetup.exe` just because one is in `redist`. It goes through a per-boot
`SetupPayloadMemory` on `SteamLaunchRuntime`, which downloads again unless this boot finished that file and it still has
the same size. It runs one download at a time, forgets the size before each download, and runs nothing when the download
fails.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 (tracer) | Run only a SteamSetup.exe this boot downloaded whole, end to end through provisionBottle | `d115ad108` | setupPayloadMemory.ts, steamLaunchRuntime.ts (+test), provisionBottle.ts (+test) |
| 2 | Real-filesystem proof of the memory's rules, and the download contract doc | `44bbc9111` | __tests__/setupPayloadMemory.test.ts, setupDownloads.ts |
| 3 | Close the todo, refresh the graph, run the planning gates | `a4b46f797` | .planning/todos/{pending→completed}/2026-12-03-steam-bottle-provisioning-...md |

## Evidence

- **Baseline (HEAD `bd5e8418b`, Windows):** provisionBottle 20/22 (the two named `GAP-17-CEF-RECREATE-RUNNING`
  Windows-only failures), steamLaunchRuntime 9/9, setupDownloads 4/4, moduleStateCensus 7/7. That is 40 tests, 38 passing.
- **RED (Task 1 step 4, old step 5):** all three new provisionBottle tests failed. The cut-file test: `downloadFile`
  called 0 times, expected 1. The failed-download test: status `done`, expected `error`, because the cut file was run.
  The three-provision test failed at its **first** provision (0 downloads), not the third as the plan predicted, because
  with the file seeded in `redist` the old code skipped the download every time.
- **GREEN:** Task 1 verify exited 0 with 45 tests and three `261203-nww` tests passing. provisionBottle is 23/25 (only the
  two allowed Windows titles fail). codecheck, eslint (provisionBottle.test.ts still at exactly 4 warnings, 0 elsewhere),
  `steam-line-ceiling` (PASS, 214 files), the existsSync grep guard and prettier all passed. Tracer gate re-run passed.
- **Task 2:** 9/9 real-filesystem tests passed against the Task 1 implementation on the first run. Task 2 verify exited 0
  with 45 tests and 12 `261203-nww` tests.
- **Mutations (Task 2 step 3):**
  - With `fetchWhole` not waiting on the tail, only the overlap test failed.
  - With "forget the size" moved after the download, only `a re-download that writes exactly the remembered size and
    rejects leaves nothing remembered` failed (expected 2 downloads, got 1).
  - Both times the file was restored from a copy. `git diff HEAD` of `setupPayloadMemory.ts` was empty before the Task 2
    commit.
- **Task 3:** the todo verify passed. `pnpm planning-gates` passed 12/12. No commit of this plan touched
  `boot_bounds.rs`, `golden_write_sites.rs` or `steamLoginPollLifecycle.test.tsx`.

## Deviations from Plan

1. **Task 1 landed as one `fix` commit, not separate RED and GREEN commits.** The RED run was done and recorded above
   before the GREEN edit, but the failing tests were not committed on their own.
2. **RED prediction differed.** The three-provision test failed at its first provision, not its third (explained above).
   The test itself is as specified.
3. **`graphify update .`** ran in the background, together with a second planning-gates run. It finished with exit 0
   ("Code graph updated"), and that planning-gates run also passed 12/12. `graphify-out` is not tracked.

## Known Stubs

None.

## Accepted residue (not run / not fixed)

- No hash or signature check of Valve's file.
- Two overlapping provisions still launch two installer windows, but they share one download.
- The two `GAP-17-CEF-RECREATE-RUNNING` tests stay red on Windows only (a path separator; CI is ubuntu).
- No live bottle provisioning was run. That needs a Mac with CrossOver.

## Self-Check: PASSED

- FOUND: src/backend/storeManagers/steam/setupPayloadMemory.ts
- FOUND: src/backend/storeManagers/steam/__tests__/setupPayloadMemory.test.ts
- FOUND: .planning/todos/completed/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
- FOUND commits: d115ad108, 44bbc9111, a4b46f797
