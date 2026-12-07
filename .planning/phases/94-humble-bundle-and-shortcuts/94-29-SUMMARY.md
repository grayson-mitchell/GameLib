---
phase: 94-humble-bundle-and-shortcuts
plan: 29
subsystem: humble-rust-switch
tags: [humble, rust, tauri, native-channels, sign-in-probe, ipc, cloudflare]

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: "94-28 Rust Humble handlers (humble_dispatch.rs), 94-23/94-26 hidden-webview action transport, 94-13 first two humble manifest entries"
provides:
  - "Seventeen Humble renderer channels served by Rust in manifest slice `humble` (fifteen invokes, humbleDisconnect and humbleStopLogin as sends on a FIFO `humble` send worker)"
  - "humbleFlowRegistration.ts, humbleLoginFlowRegistration.ts, their sidecar tests and zod entries deleted; humbleRunValidation dropped (D-28)"
  - "humbleSignIn.ts (view cache, frame applier, seed, resolver) and humbleOwnership.ts (recompute shim) in src/backend/humbleshortcuts"
  - "RUST_HUMBLE_SIGN_IN_PROBE, RUST_HUMBLE_IS_LOGGED_IN, RUST_HUMBLE_RECOMPUTE_OWNERSHIP rustInvoke channels"
  - "describe('humbleRegistrations') delete gate; schedule rows for every TS survivor"
  - "Live macOS smoke: authenticated library POST through the hidden webview passes the Cloudflare edge (200, no 403)"
affects: [94-30, 94-31, 94-32, 92]

actuals:
  tokens: 77471
  tasks: 3
  commits: 2
plan_head_before: 5bebf4db225c273a727678e7ef88e215a40e25a1
plan_head_after: 9d4ef2ee0ae98c6570a79a3e71ecc5748dfb8c59
commits: 2

tech-stack:
  added: []
  patterns:
    - "Sign-in state cached in a process-lifetime module boolean fed by shell frames (87-42 selectionView precedent), seeded by one awaited Rust call before the first probe pass"
    - "Rust applies the sign-in verdict; TS pass records the returned outcome and treats applied:false as stale"

key-files:
  created:
    - src/backend/humbleshortcuts/humbleSignIn.ts
    - src/backend/humbleshortcuts/humbleOwnership.ts
    - src/backend/humbleshortcuts/__tests__/humbleSignIn.test.ts
    - meta/backendDiCeilings/humbleshortcuts.json
  modified:
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/common/types/sidecarTransport.ts
    - src-tauri/src/native_router.rs
    - src-tauri/src/humble_dispatch.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/main.rs
    - src/backend/signInProbe/pass.ts
    - src/backend/signInProbe/verdict.ts
    - src/backend/sidecar/steamFlowRegistration.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/__tests__/humbleShortcutsShimSchedule.test.ts
    - src/backend/__tests__/longRunningChannels.test.ts
    - src/backend/__tests__/humblePortComplete.test.ts
  deleted:
    - src/backend/sidecar/humbleFlowRegistration.ts
    - src/backend/sidecar/humbleLoginFlowRegistration.ts
    - src/backend/sidecar/__tests__/humbleFlows.test.ts
    - src/backend/sidecar/__tests__/humbleLoginFlows.test.ts

key-decisions:
  - "Channel registration and the sign-in seam switch landed in one commit so TS and Rust never both write humbleConfigStore, the library files or the epoch (D-16, D-24)"
  - "humbleStartLogin and humbleReconnect leave the long-running lists: a native invoke has no 60 s sidecar bound (D-17)"
  - "New backendDiCeilings shard humbleshortcuts.json rather than humble.json, which 94-30 deletes"

patterns-established:
  - "A shell-originated sign-in frame is re-validated by sidecarInternalSendArgs before the view applies it"

requirements-completed: [SVC-04]

coverage:
  - id: D1
    description: "Seventeen Humble renderer channels native in slice humble, TS registrations deleted, IPC contract regenerated"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "src/backend/__tests__/humblePortComplete.test.ts#humbleRegistrations"
        status: pass
      - kind: unit
        ref: "src/backend/sidecar/__tests__/nativeChannelOwnership.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Sign-in probe, view cache and Steam-refresh recompute reach Rust through humbleSignIn.ts and humbleOwnership.ts"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "src/backend/humbleshortcuts/__tests__/humbleSignIn.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "Authenticated library POST through the hidden Humble webview clears the Cloudflare edge on macOS (debug humble-library-cloudflare-403 live_gate_recipe)"
    verification:
      - kind: manual_procedural
        ref: "pnpm tauri:dev smoke 2026-12-07: 10 posts status=200, 0 access_denied, 0 redirects after re-sign-in"
        status: pass
    human_judgment: true
    rationale: "A live Cloudflare edge decision on the operator's account; no unit test can observe it"

duration: n/a (two execution sessions plus operator smoke)
completed: 2026-12-07
status: complete
---

# Phase 94 Plan 29: The Humble Rust switch Summary

**Seventeen Humble renderer channels now run in Rust behind slice `humble`, both TS registrations are deleted in the same commit as the sign-in seam switch, and a live macOS Sync posted all ten library pages through the hidden webview with status 200 and no Cloudflare block.**

## Performance

- **Started:** 2026-12-07 (Task 1 commit 12:45 +1300)
- **Completed:** 2026-12-07 (smoke 14:06 launch)
- **Tasks:** 3 (2 auto/tracer commits, 1 operator checkpoint, passed)
- **Files modified:** 62 across the two commits (2253 insertions, 3409 deletions)

## Accomplishments

- Every remaining Humble renderer channel is a native channel in slice `humble`: fifteen invokes plus `humbleDisconnect` and `humbleStopLogin` as sends on a new FIFO `humble` send worker. `humbleRunValidation` has no native entry and its zod, type and preload export are gone (D-28).
- `humbleFlowRegistration.ts`, `humbleLoginFlowRegistration.ts` and their sidecar tests are deleted. `pass.ts`'s Humble arm now uses `humbleSignInView` and the `probeHumbleSignIn` resolver; `verdict.ts` no longer writes `humbleConfigStore` because Rust applies the verdict. Both former `humble.library.recomputeOwnership()` sites in `steamFlowRegistration.ts` call `recomputeHumbleOwnership`.
- Every TS survivor is a schedule row with a deletion phase, and `describe('humbleRegistrations')` gates the deletion (forbidden identifiers `registerHumbleFlows` and `registerHumbleLoginFlows`, manifest slice `humble`, floor 19).
- Live gate discharged: see Task 3 below.

## Task Commits

1. **Task 1: Tracer, the one-commit switch** - `f020c9af4` (feat)
2. **Task 2: Survivors scheduled, long-running list, `humbleRegistrations` gate** - `9d4ef2ee0` (test)
3. **Task 3: Live macOS smoke (checkpoint:human-verify)** - no code; operator-run 2026-12-07, PASS

**Plan metadata:** recorded in the docs commit that carries this file.

## Task 3: Live smoke result (pass)

Operator ran `pnpm tauri:dev` on macOS, 2026-12-07.

| Attempt | Sessions opened | Posts | Redirects off origin | access_denied | Keys shown |
|---|---|---|---|---|---|
| 13:55 and 13:58 launches (session in dev vault only) | 0 | 0 | 2 then 1 | n/a | no |
| 14:06 launch, after disconnect and re-sign-in through the app's own login window | 1 (`page loaded, session open`) | 10, all `status=200`, bytes 2550 / 5044 / 6493 / 6589 / 6623 / 6847 / 7176 / 7224 / 7280 / 7302 | 0 | 0 | yes, without a manual Refresh |

Final sync line: `Humble sync finished: libraryItems=47 committed=47/47 ok=47 denied=0 zeroKeyOrders=9 keysCached=38`. No key was revealed (D-08 stays with 94-32 item 2).

Verdict: PASS. No `status=403 bytes=4550` anywhere, so the shipped `ACTION_USER_AGENT` hidden webview is not blocked by the edge when authenticated. This discharges the "authenticated in-webview POST (library page)" item of debug `humble-library-cloudflare-403` on macOS dev (2026-12-07). Phase 94-30 may proceed.

The first attempt exposed a separate defect, recorded as a todo (see Issues Encountered): the sign-in probe reported Humble `healthy` and reqwest chunk discovery worked, but the hidden webview carried no Humble cookie and was redirected off origin, so Sync silently produced no keys.

## Files Created/Modified

See frontmatter `key-files`. Notable: `src-tauri/src/humble_dispatch.rs` (rpc fns for the three new channels, dead_code allowances dropped), `src-tauri/src/native_router.rs` (inserts plus `humble` send worker and `run_send_job` arms), `src/common/types/ipc/nativeChannels.json` (17 entries).

## Decisions Made

- One commit for channels and sign-in seam (T-94-56): at no commit do TS and Rust both write the Humble stores.
- `humbleStartLogin` and `humbleReconnect` removed from `LONG_RUNNING_CHANNELS` (in `main.rs` and its guard test), with a comment that a native invoke has no sidecar bound.
- The view-state SANCTIONED row in `moduleStateCensus` pinned at 1 for `humbleSignIn.ts`.

## Deviations from Plan

### Auto-fixed and noted

**1. [Rule 3 - Blocking] Oracle test copies kept until 94-30**
- **Issue:** The 94-18 oracle suites drove the deleted registrations through the TS Humble modules that 94-30 deletes; deleting the registrations broke them, and removing the oracle suites here would have widened the one-commit switch.
- **Fix:** Kept the oracle test copies, re-pointed at test-only helpers (`oracle/oracleFlows.ts` registers the oracle Humble flows, `oracle/humbleVerdict.ts` holds the verdict the deleted `verdict.ts` arm used to write; `signInFrames.ts` and its test were deleted). The oracle copies are removed with the TS adapter in 94-30.

**2. [Rule 1 - Bug] `pass.start` made whenReady**
- **Issue:** With the Humble view seeded asynchronously from Rust, `pass.start` could run the first probe pass before the seed resolved, reading a false view and reporting signed-out.
- **Fix:** `pass.start` now waits on the seed (whenReady) and bootstrap awaits `seedHumbleSignInView` before the boot probe pass, per the plan's fourth truth.
- **Files:** `src/backend/signInProbe/pass.ts`, `src/backend/sidecar/bootstrap.ts`.

**3. [Rule 3 - Blocking] LONG_RUNNING_CHANNELS edits in main.rs**
- **Issue:** Besides the TS test list the plan named, the Rust-side `LONG_RUNNING_CHANNELS` in `src-tauri/src/main.rs` listed the two login channels; leaving them contradicted the retirement.
- **Fix:** Removed both from `main.rs` and its guard in the Task 2 commit (`9d4ef2ee0`).

**4. [Rule 3 - Blocking] Several census floors lowered**
- **Issue:** The deletion changes measured counts in more guard suites than the plan named (flow-registration counts of 45 to 42 and 140 to 122, a file count of 22 to 16 and a floor 125 to 109 in the census suites, ipc coverage and import gates, tauriShellSource and rustInvokeSchemas pins, and others).
- **Fix:** Each floor moved to the measured count with a comment naming 94-29. The 225 visited-files floor of electronReachLedger was not touched.

**5. [Rule 3 - Blocking] New shard meta/backendDiCeilings/humbleshortcuts.json**
- **Issue:** humbleSignIn.test.ts carries jest.mock sites that need an exact-count ceiling entry; humble.json is deleted by 94-30.
- **Fix:** Added the new shard, as the plan's action anticipated.

**6. [Finding, live smoke] A session held only in the dev vault redirects the hidden webview off origin**
- **Found during:** Task 3, first attempt.
- **Issue:** The hidden action webview sends the cookie from the WebView jar, which only the app's own login window fills. With the session in the vault only, `humble_action_open: the page redirected off its origin` fired (landed host not logged; most likely `auth.humblebundle.com`), no posts ran and no keys showed, while the sign-in probe said `healthy`.
- **Resolution:** Not fixed here (out of plan scope, product behavior question). Re-sign-in through the login window cleared it. Filed as a pending todo (below).

---

**Total deviations:** 5 handled inline (Rules 1 and 3), 1 finding filed as a todo.
**Impact on plan:** None changes the plan's goal; the floors and the oracle copies are bookkeeping that 94-30 finishes.

## Issues Encountered

- Smoke attempt 1 found the vault-only-session redirect (item 6 above). Todo: `.planning/todos/pending/2026-12-07-humble-vault-only-session-redirects-sync-off-origin-silently.md`.

### Out-of-scope pre-existing failures observed (not fixed)

- `pnpm backend-di-ceilings` reports a violation in `GameStatus.progressRounding.test.tsx` (from quick 261207-h4c, not this plan).
- `cargoFeatures.test.ts` fails on the `Cargo.lock` async-compression pin.
- The `steamLibShimSchedule` and `steamServicesShimSchedule` `deletedBy` tests fail.

## Known Stubs

None.

## Threat Flags

None. No new network endpoint or trust boundary beyond the plan's threat model (the three new rustInvoke channels are sidecar-to-shell, covered by T-94-57).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 94-30 (delete the TS Humble adapter and oracle copies) is unblocked: the live gate passed, so the Cloudflare lever (reopening the hidden window with the login window's user agent) is not needed.
- The vault-only-session todo does not block 94-30 but should be folded into 94-32 or a follow-up.

## Self-Check: PASSED

- FOUND: src/backend/humbleshortcuts/humbleSignIn.ts, humbleOwnership.ts, __tests__/humbleSignIn.test.ts, meta/backendDiCeilings/humbleshortcuts.json
- MISSING (deleted as intended): humbleFlowRegistration.ts, humbleLoginFlowRegistration.ts, humbleFlows.test.ts, humbleLoginFlows.test.ts
- FOUND commits f020c9af4 and 9d4ef2ee0 (ancestors of HEAD); `git rev-list --count 5bebf4db2..HEAD` = 2

---
*Phase: 94-humble-bundle-and-shortcuts*
*Completed: 2026-12-07*
