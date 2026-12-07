---
phase: 90-steam-services-and-typescript-depot-path
plan: 15
subsystem: steam
tags: [rust, steam, tauri-shell, native-channels, sign-in, redeem, zod-retirement, sidecar-frame]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-11 sign-in; 90-12 redeem; 90-09 client setup; 90-14 the installed Services, the ports and the shell-only steamSignInChanged frame
provides:
  - STEAMSVC_SLICE and eleven native invoke handlers plus the logoutSteam send (twelve channels) answered by the Rust steamsvc slice with no sidecar fallback
  - nativeChannels.json entries for all twelve with accept and reject vectors; their zod entries, sidecar registrations and IPC snapshot rows gone
  - SignIn::sign_out_until_shutdown (registrant plus shutdown-token select) behind the fire-and-forget sign-out
  - registerSteamSignInChangedListener, the TS sign-in probe state following Rust sign-ins and sign-outs through one ordered frame (schedule row, deletedBy 94)
  - the P-13 no-live-run window note in STATE.md Blockers/Concerns
affects: [90-16, 90-17, 90-18, 94]

status: complete
commits: 3
plan_head_before: 9c0f6b6fc9dd02bb8b1d95c715b7d053445ac444
plan_head_after: 7432f008810db35ba7fe7f7f35375c14047e10dc
actuals:
  tokens: 31900
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A native steamsvc invoke is a thin async decode: strict bounded argument decode first (so a bad call is refused the same whether or not the services are installed), then the installed services awaited on the async runtime, then a log line of the channel and one outcome word"
    - "Secret-bearing arguments (password, guard code, key) are decoded into structs whose Debug prints nothing of them, and a refusal names a zod path and code only"
    - "A fire-and-forget send on a slice with invoke channels gets its own FIFO worker and a SendRoute; the worker's job spawns the work on the async runtime under a shutdown registrant and returns at once"

key-files:
  created:
    - src/backend/storeManagers/steam/session/signInFrames.ts
    - src/backend/storeManagers/steam/session/__tests__/signInFrames.test.ts
  modified:
    - src-tauri/src/native_router.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/steamAuth.ts
    - src/common/types/ipc/channelSchemas.ts
    - src/common/types/ipc/index.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/backend/sidecar/steamAuthFlowRegistration.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/storeManagers/steam/user.ts
    - src/frontend/state/SteamSignOut.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/oracle/steamSvcRedeem.oracle.test.ts
    - .planning/STATE.md

key-decisions:
  - "getSteamSyncedAt reads the library owner through ShellOwnerPort and does not require the Steam services to be installed: the stamp is the owner's, and a profile with no owner yet answers null"
  - "The fire-and-forget sign-out lives in the crate as SignIn::sign_out_until_shutdown (registrant plus shutdown-token select) because the shell has no direct tokio dependency; the shell spawns it on the tauri async runtime and a second watcher task logs an abnormal end by kind"
  - "getSteamUserInfo answers null for a signed-out profile (the TypeScript's undefined, which the wire carried as no value); the one frontend consumer type was widened to accept null, the logic already tested falsy"
  - "The redeem oracle's TypeScript runner is deleted, not left dead: every case is retired through retiredCases, the table, goldens and manifest stay for the Rust replay"

patterns-established:
  - "A domain whose last send went native loses its Sync part entirely (steamAuthSyncArgs, SteamAuthSync) instead of keeping an empty one, so ipcDomainCensus and the index intersection agree"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SC1 / D-06: the eleven steamsvc invoke channels and the logoutSteam send are native Rust with no sidecar fallback, each answering the payload its golden recorded; logoutSteam is a send and absent from the invoke map"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell steamsvc_dispatch (43 passed) and native_manifest_steamsvc_channels_are_registered_in_the_steamsvc_slice; native_manifest_vectors_valid_accept_invalid_reject over the twelve manifest entries"
        status: pass
    human_judgment: false
  - id: D2
    description: "D-15 / T-90-45 / T-90-46: the argument decodes are strict and bounded (UTF-16 units as zod counts them), a refusal carries paths and codes and never a value, and the password, guard code and key are in no Debug output or error text"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamsvc_dispatch tests: the_secret_bearing_args_never_print_their_secrets, a_refused_secret_argument_names_its_path_and_code_and_never_its_value, the_credentials_argument_is_strict_and_bounded, a_bad_argument_is_refused_whether_or_not_the_services_are_installed"
        status: pass
    human_judgment: false
  - id: D3
    description: "SC3 (registrations): the twelve registrations and their zod entries are gone; steamBottleProvision, getSteamBridgeRoute, getSteamInstallSize, steamRemoveAllCopies and persistBottleWineVersion stay; the sidecar answers each of the twelve as an unported channel"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamAuthFlows.test.ts (the native steamsvc channels are not registered in the sidecar, 12 cases), flowRegistrationCensus (invoke 9, send 0), nativeChannelOwnership, ipcDomainCensus, ipcSchemaCoverage"
        status: pass
    human_judgment: false
  - id: D4
    description: "P-10: registerSteamSignInChangedListener applies signedIn, signedOut and verdict frames with the epoch captured at receipt, records and publishes only when the flag moved, drops malformed frames, creates no timer or handle, and is a listener schedule row with deletedBy 94"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/session/__tests__/signInFrames.test.ts (17 cases) and steamServicesShimSchedule.test.ts"
        status: pass
    human_judgment: false
  - id: D5
    description: "P-13: the no-live-run window (sign-in native, the sidecar still running its own session policy and token cache) is recorded in STATE.md Blockers/Concerns"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "the plan's awk count over STATE.md Blockers/Concerns is 1"
        status: pass
    human_judgment: false
  - id: D6
    description: "A live sign-in (QR and credentials), a sign-out, a key redeem and the guided client install through the Rust channels in the running app"
    requirement: "STM-02"
    verification:
      - kind: human
        ref: "owed to the 90-18 live gate: the P-13 window forbids a live sign-in, Refresh or install until 90-18 closes it, because the sidecar still runs its own session policy and token cache"
        status: deferred
    human_judgment: true
    rationale: "A live sign-in and a burned product key cannot be exercised by a unit test, and running one while two session policies coexist would measure the coexistence, not the port. Not self-approved."

duration: 25min
completed: 2026-12-02
---

# Phase 90 Plan 15: Steam sign-in, redeem and identity channels native Summary

**Twelve Steam renderer channels (QR, credential and guard sign-in, identity, installed, synced-at, redeem, guided client install and the logoutSteam send) are answered by Rust over the installed services with strict, secret-safe decodes and no sidecar fallback, their zod entries and registrations are deleted, and a labels-only frame keeps the TS sign-in probe state in step until Phase 94.**

## Performance

- **Duration:** 25 min (2026-12-02T08:48:15Z to about 09:13Z)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 24 changed in the three task commits (2 created)

## Accomplishments

- **Tracer (Task 1):** `STEAMSVC_SLICE`, `steamStartQR` and `steamPollQR` as `NativeFuture` handlers over `services.sign_in` (never `block_on`), the manifest entries, a native-manifest slice test and handler tests that replay the golden start and poll payloads. The two zod entries and sidecar registrations were deleted in the same commit, the returns typed in `native.ts` as the Humble precedent did.
- **Ten more channels (Task 2):** `steamPollCredential`, `steamStartCredentials` (`{username 1..64, password 1..1024}`), `steamSubmitGuard` (1..16), `getSteamUserInfo` (stored `userData` or null), `checkSteamInstalled`, `getSteamSyncedAt` (owner stamp or null), `redeemSteamKey` (the crate's `RedeemPayload::validate`), `steamClientSetupStart` and `steamClientSetupRecheck` (1..64), and the `logoutSteam` send (`SendPayload::SteamLogout`, a `SendRoute` and FIFO worker on the `steamsvc` slice, the `run_send_job` arm calling `steam_logout`). `SignIn::sign_out_until_shutdown` holds a `steam-signout` registrant and stops on the shutdown token.
- **Listener and window (Task 3):** `registerSteamSignInChangedListener` (signedIn, signedOut, verdict), registered with the other shell-frame listeners, with its schedule row and the P-13 window line in STATE.md.

## Task Commits

1. **Task 1 (tracer): steamStartQR and steamPollQR native** - `2301a0312`
2. **Task 2: the other eleven channels native, including the logoutSteam send** - `4d1f6da44`
3. **Task 3: the sign-in frame listener, its schedule row and the window note** - `7432f0088`

The tracer gate: default `end-of-phase` mode with an automated-only `<verify>`, so Task 1's checks were re-run end to end before expansion (contract check, shell tests, clippy and rustfmt over the touched files, jest, codecheck, prettier) and passed.

## Verification

- `pnpm check:ipc-contract`: up to date. `pnpm codecheck`: clean.
- `cargo test --bin gamelib-shell`: 1125 passed (43 in `steamsvc_dispatch`, 9 `native_manifest` tests). `cargo clippy --bin gamelib-shell --tests` and `rustfmt --check` over `steamsvc_dispatch.rs`, `native_router.rs` and `signin.rs`: no finding. `cargo clippy -p gamelib-steamsvc --all-targets -D warnings`: clean.
- jest over the touched suites (`steamAuthFlows`, `ipcSchemas/steamAuth`, `flowRegistrationCensus`, `ipcDomainCensus`, `ipcSchemaCoverage`, `nativeChannelOwnership`, `steamSvcRedeem.oracle`, `signInFrames`, `steamServicesShimSchedule`, `sidecarInternal`) all pass; `ipcSchemaCoverage` is green again (the 90-14 interim red). The frontend `state`, `Login` and `preload` projects pass (1043 tests). Prettier over every written TS and JSON path: clean.
- Acceptance: `"slice": "steamsvc"` appears 12 times in `nativeChannels.json`; the verify's `git grep` of the twelve registrations in `steamAuthFlowRegistration.ts` finds none; the five staying channels are still registered; `signInFrames.ts` has no `setTimeout`, `setInterval` or `new Promise`; the STATE.md window line appears once in Blockers/Concerns.

## Decisions Made

See `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The native manifest emits no Args structs, so "the generated Args" do not exist**
- **Found during:** Task 1
- **Issue:** the plan says handlers validate with the generated Args and that the Args structs carry `deny_unknown_fields`; `genIpcContract` emits only the channel name sets for native channels (the 83 design: the handler's own decode is the schema).
- **Fix:** each handler has a hand-written strict decode in `steamsvc_dispatch.rs` (a `deny_unknown_fields` struct for the credentials, bounded text for the rest, the crate's `RedeemPayload::validate` for redeem), with zod-vocabulary paths and codes in the refusal and a `Debug` that prints nothing of the secrets. The manifest vectors pin them.
- **Commits:** `2301a0312`, `4d1f6da44`

**2. [Rule 3 - Blocking] The shell has no direct tokio dependency**
- **Issue:** the `logoutSteam` job needs a registrant plus a shutdown-token select around `sign_out`, which wants `tokio::select!`.
- **Fix:** the select lives in the crate (`SignIn::sign_out_until_shutdown`, which already used `tokio::select!` for `spawn_detached`); the shell spawns it on `tauri::async_runtime` and a second task logs an abnormal end by kind. `signin.rs` is therefore a modified file the plan did not list.
- **Commit:** `4d1f6da44`

**3. [Rule 3 - Blocking] Census tests, ledgers and types the plan did not list**
- **Issue:** removing the registrations and zod entries moved several pinned numbers and shapes: `flowRegistrationCensus` (invoke 20 -> 9, send 1 -> 0), `ipcSchemaCoverage`'s invoke floor (150 -> 140; 157 registered before, 146 after), `nativeChannelOwnership`'s multi-registration ledger, `ipcDomainCensus` (an empty `SteamAuthSync` part), and the frontend `SteamSignOut.ts` type of `getSteamUserInfo`.
- **Fix:** counts updated with a 90-15 comment; the now-empty `steamAuthSyncArgs`/`SteamAuthSync` removed from `steamAuth.ts`, `channelSchemas.ts` and `index.ts` rather than kept empty; `SteamSignOut.ts` widened to `SteamUserData | null | undefined` (a type change only, the check was already falsy). The registration scan reads comments, so `steam/user.ts`'s two stale `addListener('logoutSteam'/'quit')` quotes were reworded; that retired the `logoutSteam` ledger entry and `user.ts`'s share of `quit`.
- **Commit:** `4d1f6da44`

**4. [Rule 1 - Plan inconsistency] The redeem oracle could not keep its TypeScript run**
- **Issue:** the plan says to retire every case with `retiredCases`; the file's runner drove `registerSteamAuthFlows`'s `redeemSteamKey` handler and `validateInbound('redeemSteamKey')`, both gone, and an "every ambiguous case records one redeem call" test that ran the runner.
- **Fix:** the runner and that test are deleted (the case table, committed goldens and manifest stay, and `golden_redeem.rs` keeps replaying them); the header says how to re-record. No behaviour the goldens pin changed.
- **Commit:** `4d1f6da44`

**5. [Rule 1 - Plan inconsistency] The `listener` schedule row has no `callers` field**
- The plan's row text names `callers: ['src/backend/sidecar/handlers.ts']`; this schedule test's row type has none (the `steamLibShimSchedule` one does) and checks that some other non-test file calls the helper. The row carries `why` instead; `handlers.ts` is what satisfies the check.

**Total deviations:** 5 (3 Rule 3, 2 Rule 1), none changing a behaviour the plan describes.

## Issues Encountered

- The `userData` of a profile with no stored account answers `null` natively; the TypeScript answered `undefined`, which the wire already carried as no value, so no renderer behaviour moved.
- Out-of-scope findings (the knip ratchet's three findings in untouched files, and unrelated `jest src/backend` failures on this machine) are logged in `deferred-items.md`. The pre-existing 12 shell clippy errors, the `ipc_contract.rs` rustfmt diff, `steamLibPortComplete` D-30 and `humbleFixtureRedaction` are unchanged and not touched.

## Known Stubs

None.

## Threat Flags

None beyond the register. T-90-45 (bounded strict decodes and manifest reject vectors), T-90-46 (redacted `Debug`, value-free refusals, channel-and-outcome-only log lines), T-90-47 (`logoutSteam` is a send, absent from the invoke map, proven by the slice test) and T-90-48 (shell-only channel, strict schema, malformed frames dropped) are mitigated by the tests under `coverage`; T-90-SC: no package was installed.

## Next Phase Readiness

90-16 and 90-17 move the TS callers onto the `steamsvc_*` shims and delete the TS sign-in, redeem and client-setup code the oracles still call directly. The P-13 window is open: do not run a live sign-in, Refresh or install until 90-18. The coverage D6 live run is owed to that gate.

## Self-Check: PASSED

- Created files exist: `signInFrames.ts` and `signInFrames.test.ts`.
- Commits `2301a0312`, `4d1f6da44`, `7432f0088` are ancestors of HEAD; `git rev-list --count 9c0f6b6fc..HEAD` was 3 at SUMMARY time, matching `commits: 3`.
