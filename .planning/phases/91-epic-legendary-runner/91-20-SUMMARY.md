---
phase: 91-epic-legendary-runner
plan: 20
subsystem: infra
tags: [legendary, epic, rust, rustinvoke, shim, download-manager, stall-watchdog, survivor-schedule, oracle]

requires:
  - phase: 91-19
    provides: "RUST_LEGENDARY_INSTALL and RUST_LEGENDARY_UPDATE rustInvoke channels, the legendaryProgress shell frame schema"
  - phase: 91-14
    provides: "the Rust legendary_install and legendary_update ops and the legendaryProgress frame they send"
  - phase: 88.2
    provides: "the abort registry's forward to launch_runner_abort"
provides:
  - "legendaryInstall and legendaryUpdate: the D-12 typed shims (one returned requestRustInvoke call each), deleted by 93"
  - "registerLegendaryProgressListener: the shell's legendaryProgress frame onto the backend bus as progressUpdate-<app>, so the install stall watchdog stays fed"
  - "LegendaryGame.install and update slimmed to the shims plus the TS post-steps; a rejected call rejects (no fallback, D-13)"
  - "legendaryShimSchedule.test.ts: the survivor schedule with discovery both ways, planted fixtures and a floor"
  - "the install and update oracle cases retired from compare mode (goldens stay, the Rust replay holds the Rust ops to them)"
affects: [91.1, 93]

actuals:
  tokens: 16000
  tasks: 3
  commits: 2
plan_head_before: 7c9d29ebc8c4df704fff25332e1b99148706f76f
plan_head_after: 8e5acd8b4c88690ad6062d090ec4301df567289c

tech-stack:
  added: []
  patterns:
    - "a Rust-owned run still registers its app name in the TS abort registry for as long as it runs, because the stall watchdog and the queue's terminal-error branch ask has() before they abort; call() then also forwards the id to Rust"
    - "a survivor schedule's wiring entries are file#name when the register* helper lives beside the shim in its own file; the helper's file must be imported by a non-test file"
    - "an oracle slice whose TS flow is cut over keeps its goldens and skips recording through a RETIRED list, with a test that the goldens exist and the Rust replay names the slice, both case prefixes and as many replayed cases"

key-files:
  created:
    - src/backend/legendaryrust/flows.ts
    - src/backend/legendaryrust/progressFrames.ts
    - src/backend/legendaryrust/__tests__/flows.shims.test.ts
    - src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts
    - src/backend/__tests__/legendaryShimSchedule.test.ts
    - .planning/todos/pending/2026-12-02-stall-watchdog-has-gate-sees-no-abort-for-rust-runner-installs-gog-nile.md
    - .planning/todos/pending/2026-12-02-legendary-install-mac-post-steps-lost-oracle-coverage-after-cutover.md
  modified:
    - src/backend/storeManagers/legendary/games.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/sidecar/__tests__/ipcSchemaCoverage.test.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts

key-decisions:
  - "The listener is wired in handlers.ts beside registerRunnerOutputListener (the boot's register-handlers step), not in bootstrap.ts: that is where the analog is wired and where the schema-coverage test sees a registered channel"
  - "LegendaryGame.install and update hold the app name in the abort registry while the Rust call runs (withAbortRegistered): without it the stall watchdog's has() gate would only warn and a stalled Epic install would never be ended"
  - "The EA and Ubisoft launcher installs (installEA, installUbisoft) are deleted from games.ts: Rust installs them inside the same legendary_install op, and TS skips its post-steps for a third-party title"
  - "The install and update oracle cases are retired, not re-pointed: the TS no longer runs the recorded flow"

patterns-established:
  - "Pattern: the shim answers unknown and the caller reads { status, error? } with a zod schema, so a lost or forged reply rejects instead of being trusted"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "A queued Epic install and update reach Rust through the two D-12 shims with exactly the arguments the channel's zod tuple takes; the answer is read back and a rejected call rejects the install (no fallback)"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/legendaryrust/__tests__/flows.shims.test.ts (10 passed); src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts (11 passed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The stall watchdog keeps seeing Rust progress: a legendaryProgress frame is validated and emitted as progressUpdate-<app>; a malformed frame is dropped; no timer or handle is created"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "flows.shims.test.ts (registerLegendaryProgressListener, 5 cases); ipcSchemaCoverage.test.ts (legendaryProgress registered, AWAITING_LISTENER deleted)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The queue's cancel reaches the Rust run (callAbortController forwards launch_runner_abort for an install in flight) and the answer abort skips the post-steps"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "installShimCutover.test.ts (the queue's cancel reaches the Rust run)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The D-12 survivors cannot exist unscheduled or outlive Phase 93, and the oracle suite stays green with the install and update cases retired"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/legendaryShimSchedule.test.ts (27 passed, incl. the planted fixtures and the wiring-removal copy); flows.oracle.test.ts (42 passed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Live behaviour: an Epic install and update queued in the real app run from Rust over the bundled legendary, its progress reaches the renderer and the queue, and cancel ends it"
    verification: []
    human_judgment: true
    rationale: "No test drives the real shell, sidecar and legendary together; live proof is the phase's human UAT."

duration: 35min
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 20: Epic install and update cut over to Rust Summary

**A queued Epic install or update now runs in Rust through two typed shims, `legendaryInstall` and `legendaryUpdate`, with the install stall watchdog still fed by a `legendaryProgress` listener, both survivors scheduled for deletion in Phase 93, and the full local suite green.**

## Performance

- **Duration:** about 35 min
- **Completed:** 2026-12-02T05:25:00Z
- **Tasks:** 3 (one tracer, two auto)
- **Files modified:** 11 (7 created, including two todos)

## Accomplishments

- `src/backend/legendaryrust/flows.ts`: the two shims, each one returned `deps.requestRustInvoke(RUST_LEGENDARY_INSTALL | RUST_LEGENDARY_UPDATE, [args])` with `RustInvokeArgsOf` request types. `LegendaryGame.update` is one call; `LegendaryGame.install` is one call plus the TS-owned post-steps (shortcuts, and on macOS for a Mac install the `refreshInstalled` and arch check). The TS argv, install info, progress parse, out-of-memory retry and the EA and Ubisoft installer code left `games.ts` (`MemoryError` count 1 to 0).
- `registerLegendaryProgressListener` validates each `legendaryProgress` frame with the 91-19 schema and emits `progressUpdate-<appName>` on the backend bus (a `null` number becomes an absent field); the stall watchdog's re-arm path is fed. The `AWAITING_LISTENER` exemption in `ipcSchemaCoverage.test.ts` is deleted.
- The queue's cancel is pinned: with the boot's `forwardAbort` over `runnerAbort`, `aborts.call(appName)` for an install in flight sends `launch_runner_abort` and the install answers `{ status: 'abort' }`.
- `legendaryShimSchedule.test.ts`: two `shim` rows with `deletedBy: 93`, `registerLegendaryProgressListener` in the install row's `wiring`, discovery of every value export under `legendaryrust/` and every function holding a `requestRustInvoke(RUST_LEGENDARY_*` call, planted fixtures for each detector, the floor, and 91.1 an allowed `deletedBy` with the rows to come named in the header.
- `flows.oracle.test.ts`: the install and update cases (33) are skipped from recording via `RETIRED_AFTER_CUTOVER`; their goldens stay, and a test asserts each exists and that `golden_flows_install.rs` names the slice, both case prefixes and `REPLAYED_FLOOR` equal to the retired count. The manifest is unchanged.

## Task Commits

1. **Task 1: Tracer, the install and update through the shims, the progress frame onto the bus** - `69dfd2d5f` (feat). The tracer gate (`<verify>` automated-only, end-of-phase mode) was re-run end to end before expansion: the two new suites, `ipcSchemaCoverage`, `pnpm codecheck` and prettier green. Tracer verified end-to-end, expanding.
2. **Task 2: The legendary survivor schedule and the retired oracle cases** - `8e5acd8b4` (test)
3. **Task 3: The full local suite** - no files changed, so no commit; results below.

**Plan metadata:** the docs commit that follows this SUMMARY.

## Full local suite (Task 3)

All on macOS, at `8e5acd8b4`:

| Command | Result line |
| --- | --- |
| `cargo test -q -p gamelib-safety -p gamelib-testutil` | `test result: ok.` for every binary (30, 55, 2, 8 passed) |
| `cargo test -q -p gamelib-proc` | `test result: ok.` for every binary (47, 23, 1, 16 passed) |
| `cargo test -q -p gamelib-legendary -p gamelib-legendary-cli -p gamelib-launch -p gamelib-engine --features gamelib-legendary/harness --no-fail-fast` | every `test result:` line `ok`, no `FAILED`, no compile error (largest binaries 200 and 183 passed) |
| `cargo test -q --bin gamelib-shell` | `test result: ok. 1075 passed; 0 failed; 2 ignored` |
| `pnpm codecheck` | exit 0 |
| `pnpm check:ipc-contract` | `ipc_contract.rs is up to date`, `ipcSchemaSnapshot.json is up to date` |
| `pnpm planning-gates` | `12/12 planning gates passed.` |
| `pnpm lint` | `0 errors, 577 warnings`; `production: PASS \| tests: PASS` |
| Jest: `legendaryFixtureRedaction`, `legendaryChannelParity`, `legendaryShimSchedule`, `cargoFeatures`, `fakeHomeIsolation`, `engineWineShimSchedule`, `storeMirrorSchedule` | `Test Suites: 7 passed, 7 total; Tests: 119 passed` |
| Jest: `src/backend/storeManagers/legendary` (every legendary oracle test) | `Test Suites: 17 passed; Tests: 602 passed` |
| Jest: whole Backend project (extra) | `597 passed, 2 failed`: `iconGeometry.oracle.test.ts` and `valveClient.test.ts`, both already in `deferred-items.md` and unrelated |

**Three-OS CI owed (D-32b): push the branch and watch `rust-test.yml` and `test.yml`.**

## Decisions Made

See `key-decisions`. In short: the listener sits in `handlers.ts`; the registry entry keeps the watchdog able to abort a Rust run; the TS EA and Ubisoft installers are deleted (Rust owns them); the install and update oracle cases are retired rather than re-pointed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The stall watchdog could not abort a Rust install**
- **Found during:** Task 1
- **Issue:** `withStallTimeout` and the queue's terminal-error branch call `aborts.call(appName)` only when `aborts.has(appName)`. The TS command runner no longer registers a controller (88.2), so for the Rust install `has()` is false: a stalled install would be warned about and never ended, defeating the point of feeding the watchdog (T-91-46).
- **Fix:** `LegendaryGame.install` and `update` hold the app name in the registry for as long as the Rust call runs (`withAbortRegistered`); `call()` still forwards to Rust. Tests assert the entry exists while the call is in flight and is gone after a resolve or a rejection.
- **Files modified:** `src/backend/storeManagers/legendary/games.ts`, `installShimCutover.test.ts`
- **Committed in:** `69dfd2d5f`
- **Follow-up:** GOG and Nile runner installs have the same gap since 88.2 and are out of scope: todo `2026-12-02-stall-watchdog-has-gate-sees-no-abort-for-rust-runner-installs-gog-nile.md`.

**2. [Rule 1 - Plan fact] The listener is wired in `handlers.ts`, not `bootstrap.ts`**
- **Found during:** Task 1
- **Issue:** The plan says to wire it "where `registerRunnerOutputListener` is wired" and lists `bootstrap.ts` with a `grep -c registerLegendaryProgressListener src/backend/sidecar/bootstrap.ts` == 1 criterion. `registerRunnerOutputListener` is called in `handlers.ts` (the boot's `register-handlers` step), and that is also where `ipcSchemaCoverage.test.ts` observes registrations, so wiring it in `bootstrap.ts` would have left the channel looking unregistered.
- **Fix:** Wired in `handlers.ts` (`registerLegendaryProgressListener(ipc, deps.services.appRuntime.events)`); `bootstrap.ts` is unchanged. The criterion's intent (wired once at boot) is met: `grep -c registerLegendaryProgressListener src/backend/sidecar/handlers.ts` is 2 (import and call), `bootstrap.ts` 0.
- **Files modified:** `src/backend/sidecar/handlers.ts`
- **Committed in:** `69dfd2d5f`

**3. [Rule 3 - Blocking] The schedule's `wiring` must name a helper in another file**
- **Found during:** Task 2
- **Issue:** The humble schedule's `wiring` is validated against the row's own file; the listener lives in `progressFrames.ts`, the install shim in `flows.ts`.
- **Fix:** `wiring` entries are `file#name`, each a `register*` export the file holds and a file some non-test module imports. Planted fixtures prove each refusal, and a scratch copy of the real schedule without the entry leaves the listener unscheduled (the plan's "checked once locally", kept as a test).
- **Files modified:** `src/backend/__tests__/legendaryShimSchedule.test.ts`
- **Committed in:** `8e5acd8b4`

**4. [Rule 1 - Plan fact] `installEA` and `installUbisoft` are deleted too**
- **Found during:** Task 1
- **Issue:** The plan names `onInstallOrUpdateOutput` as the one TS survivor in `games.ts`. The two third-party launcher installers were not named, but the Rust `legendary_install` op runs them (`install_launcher`), so the TS copies became dead code.
- **Fix:** Removed with their imports; TS skips its post-steps for a third-party title (a cut-over test pins it). `onInstallOrUpdateOutput`, `getCurrentDownloadSize` and `setCurrentDownloadSize` stay (the progress and EOS oracles still drive them).
- **Files modified:** `src/backend/storeManagers/legendary/games.ts`
- **Committed in:** `69dfd2d5f`

---

**Total deviations:** 4 (1 Rule 2, 2 Rule 1 plan facts, 1 Rule 3). **Impact:** none on the plan's goal; the first is a real defect the cut-over would have introduced.

## Issues Encountered

- The Mac post-step branch (`refreshInstalled`, arch check) lost its four oracle cases to the retirement the plan asks for, and the cut-over test covers only the shortcut step and a non-Mac platform. Recorded as todo `2026-12-02-legendary-install-mac-post-steps-lost-oracle-coverage-after-cutover.md` (91.1 moves that state to Rust).
- Two Jest suites fail with or without this plan (`iconGeometry.oracle.test.ts`, `valveClient.test.ts`); already in `deferred-items.md`.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model. T-91-45 (no TS fallback: each shim is one returned call, the cut-over test asserts a rejected call rejects and the registry entry is released), T-91-46 (the listener re-emits `progressUpdate-<app>`, the shims test pins it, and the registry entry from deviation 1 lets the watchdog act) mitigated; T-91-SC no package installed.

## Next Phase Readiness

91.1 can add its rows (stub, mirror, sign-in handlers) to `SCHEDULE` in `legendaryShimSchedule.test.ts` (91.1 is an allowed `deletedBy`). Phase 93 deletes the two shims, the listener and the watchdog together. Live proof (an Epic install, update and cancel through the real shell) and three-OS CI (`rust-test.yml`, `test.yml`) are owed.

## Self-Check: PASSED

- Files `src/backend/legendaryrust/flows.ts`, `src/backend/legendaryrust/progressFrames.ts`, `src/backend/legendaryrust/__tests__/flows.shims.test.ts`, `src/backend/storeManagers/legendary/__tests__/installShimCutover.test.ts` and `src/backend/__tests__/legendaryShimSchedule.test.ts` exist.
- Commits `69dfd2d5f` and `8e5acd8b4` are ancestors of HEAD.
- Acceptance: `grep -c MemoryError games.ts` is 0; the cut-over test asserts the rejected-shim case rejects; `grep -c 'deletedBy: 93'` in the schedule is 4 (the two rows, the planted-fixture default and one allowed-phase assertion); every Task 3 command exited 0.
