---
phase: 90-steam-services-and-typescript-depot-path
plan: 04
subsystem: testing
tags: [oracle, golden, session, signout, redeem, steam, jest, rust-port]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-01 steamServicesOracle harness (scripted rustInvoke, recordStep, manifest floors, fake HOME, pinned clock)
provides:
  - golden/session (28 cases) recorded from SteamUser over RustCmSession
  - golden/signout (6 cases) recorded from SteamUser.logout with the call order observed, not asserted by hand
  - golden/redeem (23 cases) recorded through the registered redeemSteamKey handler and the sidecar's zod verdict
affects: [90-08, 90-11, 90-12, 90.2]

actuals:
  tokens: 63700
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A call-through jest.spyOn on applySignInVerdict records the verdict (store, outcome, epoch, result) as an outcome, so a healthy verdict that changed nothing is still on the record"
    - "A sign-out order is recorded by wrapping every observable part (the Rust seam, both session resets, the lease reset, the generation counter, config deletes, noteSignedOut) with one appender, and the golden's result.order is that list"
    - "A key-free log assertion captures every logger export per step and fails on the key; the golden keeps only keyFreeLogs: true, with a canary that the capture is non-empty"
    - "Boundary cases record two steps: validateInbound (the sidecar's zod verdict) and the handler driven directly (its own invalid-request check)"

key-files:
  created:
    - src/backend/__tests__/oracle/steamSvcSession.oracle.test.ts
    - src/backend/__tests__/oracle/steamSvcSignout.oracle.test.ts
    - src/backend/__tests__/oracle/steamSvcRedeem.oracle.test.ts
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signout/
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/redeem/
  modified: []

key-decisions:
  - "Floors are the recorded counts: SESSION_FLOOR 28, SIGNOUT_FLOOR 6, REDEEM_FLOOR 23, each equal to its MANIFEST floor (the plan asked for at least 16, 4 and 18)"
  - "Task 1 carried SESSION_FLOOR 1 and Task 2 raised it to 28; syncManifest raises a floor and never lowers one"
  - "The redeem boundary is driven as validateInbound first and the handler second, because in the sidecar the zod schema refuses every malformed payload before the handler runs, so the handler's own invalid-request answer is reachable only by a direct call"

patterns-established:
  - "Session and signout cases are tagged sign-in, refusals a restart replays (token-absent, token-unreadable, shutdown) crash-boot-reconcile, every redeem case redeem-errors"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "golden/session pins every acquire refusal, the credentialsMissing latch for an absent token, the credential-refusal verdict by eresult (5, 15, 26, 27, 63) and by name, the sign-out and shutdown generation fences during a logon, the healthy verdict, acquireOpen, ensureConnected and the lease table (latest lease wins, leaseUnknown with none held)"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcSession.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/signout pins the exact sign-out order: generation bump, leases dropped, steamcm_anon_close {reason:'logout'}, sign-in state reset, trigger reset, steamcm_session_logout, keyring delete, isLoggedIn/userData/credentialsMissing deleted, noteSignedOut last"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcSignout.oracle.test.ts#records the sign-out order the plan pins"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/redeem pins every EPurchaseResult bucket, the ambiguous result with and without a pre-redeem licence list (never resent), a transport failure, not-connected and the malformed-payload boundary, with no log line holding the key"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcRedeem.oracle.test.ts"
        status: pass
    human_judgment: false

duration: 9min
completed: 2026-12-02
status: complete
plan_head_before: b553b3c30fbe177ce5287d6d4b2ebd45d49ee293
plan_head_after: a0e5f42752496ec31e5a201977b27c82102cb67f
commits: 3
---

# Phase 90 Plan 04: Session, sign-out and redeem goldens Summary

**57 goldens recorded from the TypeScript session policy, sign-out and redeem (28 session, 6 signout, 23 redeem), so the Rust ports in 90-08, 90-11 and 90-12 replay recorded fences, call orders and never-resend behaviour instead of hand-typed expectations.**

## Performance

- **Duration:** 9 min (2026-12-02T03:56:01Z to 04:05:17Z, plus SUMMARY)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 63 changed (3 TypeScript oracle tests, 60 golden fixtures)

## Accomplishments

- **golden/session (28):** the tracer (`session--acquire-ok-healthy`: keyring read, `steamcm_session_acquire`, `steamcm_licenses`, product info, release, one `applySignInVerdict` `healthy` answering `unchanged`); `shutting-down`, `not-signed-in`, `token-unreadable-timeout` (the second acquire is served from the failure memo), `token-absent-sets-credentials-missing` (config holds `credentialsMissing: true`), `acquire-rejects-client-not-ready`, an acquire refused with no refusal field; `logon-rejected-credential` (eresult 15: verdict `expired`, latched, `record` and `publish` outcomes), the same by name only, and eresult 5, 26, 27 and 63; `logon-rejected-not-credential` (84: no verdict, the next acquire clears the failure) and without a detail; `signout-during-logon` (the lease is released, answer `not-signed-in`) and `shutdown-during-logon` (answer `shutting-down`); `licences-unreadable` (licences null, client still ok) and `licences-rejects-client-not-ready`; `acquire-open-none` (three refusal shapes) and `acquire-open-reuse`; `ensure-connected-open` (deletes `credentialsMissing`), `-closed-acquires` (acquire with `user-refresh`, then release), `-status-rejects-acquires` and `-closed-refused`; `two-leases-latest-wins`, `no-lease-unknown` (a stale live client fails `leaseUnknown`) and `with-token-override` (no keyring call, signed out).
- **golden/signout (6):** `signed-in-with-lease`, `rust-logout-rejects` (order unchanged), `clear-token-fails`, `then-acquire-refused`, `clears-credentials-missing`, `already-signed-out` (run twice). Every case records the order `generationBump, leasesDropped, steamcm_anon_close, resetSignInState, resetSteamAuthTrigger, steamcm_session_logout, keyring_delete, config.delete:isLoggedIn, config.delete:userData, config.delete:credentialsMissing, noteSignedOut`, and a dedicated test asserts that sequence for the first case. The anonymous client is the real one, so `steamcm_anon_close {reason:'logout'}` is a recorded Rust call.
- **golden/redeem (23):** `ok` (eresult 1 with a package list), the eight verdict buckets (9 `already-owned`, 53 `rate-limited`, 14, 15, 13, 24, -1 and 2 `invalid`), a rejection carrying a numeric verdict, a rejection without one and an op failure without one (both `redeem-failed`), `not-connected`; five ambiguous cases (`no-prelist`, `verified-new-package` answering `success` with `{ "777": "" }`, `no-new-package`, `verify-lease-refused`, `verify-licences-unknown`), each asserted to hold exactly one `steamcm_redeem_key`; and the boundary (`malformed-store`, `empty-key`, `non-string-key`, `null-payload`, `zod-only-rejections`).

## Task Commits

1. **Task 1 (tracer): the first acquire recorded into golden/session** - `7078a1002`
2. **Task 2: the rest of golden/session, and golden/signout** - `e1cd18616`
3. **Task 3: golden/redeem** - `a0e5f4275`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default `end-of-phase` mode, automated-only verify): it passed in compare mode before expansion.

## Verification

- `pnpm exec jest --runTestsByPath` over all six `steamSvc*` oracle tests, compare mode (`GAMELIB_WRITE_STEAMSVC_GOLDEN` unset): 6 suites, 148 tests, passing.
- Manifests with `count == floor`: session 28/28, signout 6/6, redeem 23/23.
- `npx prettier --check` over the three TypeScript files (the fixture folders are prettier-ignored, confirmed with `--file-info`); `npx eslint` clean; `tsc --noEmit` reports nothing in the new files.
- Acceptance: the tracer's rust list is `steamcm_session_acquire, steamcm_licenses, steamcm_product_info, steamcm_session_release` with one `applySignInVerdict` `healthy`; `signout--signed-in-with-lease` records `steamcm_anon_close {reason:'logout'}` before `steamcm_session_logout`, the keyring `delete` after it and `noteSignedOut` last; `session--token-absent-sets-credentials-missing`'s config holds `credentialsMissing: true`; every `redeem--ambiguous-*` records one `steamcm_redeem_key`.
- One acceptance line is met in spirit, not by the literal grep. `grep -rl AAAAA-BBBBB-CCCCC` over golden/redeem lists 20 files, not only those where the key is a `steamcm_redeem_key` argument: the synthetic key also appears as the step `input` payload (the four boundary cases carry it only there). Every occurrence is a `"key"` field of a recorded input or Rust argument, none is in a log entry (a golden holds no log lines), and the test fails if any captured log line contains the key.

## Decisions Made

See `key-decisions` above. All goldens were recorded by the TypeScript under `GAMELIB_WRITE_STEAMSVC_GOLDEN=1`; nothing is hand-typed and nothing is recorded from Rust.

## D-18 candidates

Wrong-looking behaviours recorded as they are. The Rust plan that copies each one files the todo.

| Case | What looks wrong | Suggested severity |
| ---- | ---------------- | ------------------ |
| `session--token-absent-sets-credentials-missing` | An absent token writes `credentialsMissing: true` straight to the config store, with no `applySignInVerdict`, no `record` and no `publish`, so the renderer's sign-in row is not told until something else publishes. The credential-refusal path (`session--logon-rejected-credential`) goes through the verdict and publishes. | medium |
| `session--ensure-connected-open` | An open session deletes `credentialsMissing` directly, again without a verdict or a publish, so a stale "sign in" row can outlive the repair until the next publish. | minor |
| `signout--clear-token-fails` | A failed `keyring_delete` is swallowed by the slot store, so `logout()` clears `isLoggedIn`/`userData` and finishes while the Keychain still holds the token; the next `getCredentials()` returns it. (Same root as `token--failed-clear-leaves-invalidated` from 90-01.) | medium |
| every `signout--*` | `resetSignInState` resets the QR state to `waiting` but the credential state to `error` (`cred: {status: 'error'}`), so the two sign-in tracks do not return to the same initial value. | minor |
| `session--logon-rejected-without-detail` | A `logon-rejected` refusal with no `logonFailure` records no failure and no verdict, so `getLogonFailure()` is null for a refusal the caller was told was a rejection. | minor |
| `redeem--malformed-store`, `redeem--empty-key`, `redeem--non-string-key`, `redeem--null-payload` | In the sidecar the zod schema (`IPC_INVALID_ARGS`) refuses these before the handler runs, so the handler's own `invalid-request` check is reachable only by a direct call. The port must answer `IPC_INVALID_ARGS` on the wire and may drop the second check. | minor |
| `redeem--not-connected` | Every acquire refusal (signed out, token absent, token unreadable, logon rejected, shutting down) answers the same `not-connected`, so the user cannot tell a credential refusal from a transient one. | minor |

## Deviations from Plan

None - plan executed exactly as written. Additions inside the plan's scope: more cases than the floors the plan named (28, 6 and 23 against 16, 4 and 18), because the credential-refusal eresult set, the shutdown fence, the unknown-licence verify paths and the zod-only rejections were each worth pinning for the port, and a dedicated test that asserts the sign-out order list and one that asserts a single `steamcm_redeem_key` per ambiguous case.

## Issues Encountered

- The first `session--two-leases-latest-wins` script queued three `steamcm_product_info` replies for two calls; the drained-queue assertion caught it and the script was corrected before the first commit that held that case.
- `REDEEM_FLOOR` was first set to 18 against 23 cases; the manifest was deleted and re-recorded at 23 so count equals floor. No fixture content changed.
- `signout--signed-in-with-lease` was first seeded with `credentialsMissing: true`; the acquire's `healthy` verdict cleared it before the sign-out, so the delete was not exercised. The seed moved to the new `signout--clears-credentials-missing` case.

## Known Stubs

None.

## Threat Flags

None. The only new surface is test-only code and fixtures; every secret in a golden is the synthetic `fake-refresh-token-0001`, `fake-refresh-token-0002` or the key `AAAAA-BBBBB-CCCCC`, and paths are rewritten to `<HOME>`. Threat register: T-90-09 (no key in a captured log line, asserted per step with a non-empty-capture canary), T-90-10 (every ambiguous case pins one `steamcm_redeem_key`) and T-90-11 (`session--signout-during-logon` pins the release and `not-signed-in`) are mitigated by the tests above; T-90-SC: no package was installed.

## Next Phase Readiness

90-08 (session policy), 90-11 (sign-out) and 90-12 (redeem) can replay these families through the 90-02 loader. 90.2's live gate items 5 and 6 can be localised to a case by its tag.

## Self-Check: PASSED

- Created files exist: the three oracle tests and the three MANIFEST.json files.
- Commits exist on HEAD: `7078a1002`, `e1cd18616`, `a0e5f4275`.
