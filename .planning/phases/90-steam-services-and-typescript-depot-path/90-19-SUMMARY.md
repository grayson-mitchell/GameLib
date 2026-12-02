---
phase: 90-steam-services-and-typescript-depot-path
plan: 19
subsystem: steam
tags: [typescript, rust, steam, sc3, rustinvoke, ipc-contract, port-complete-gate]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-18 the Refresh and auth trigger on Rust (no TS caller of any retired channel left); 90-17 the sidecar on the session shim; 90-16 the steamsvc shims; 90-14 the in-process Refresh host
provides:
  - cm/ is gone by name: the lease-bound client, the live-lease client, invokeSteamCm, the anonymous client and the CM types live in session/leaseClient.ts and session/steamCmTypes.ts
  - userTypes.ts and tokenStore.ts are gone by name: session/sessionTypes.ts and sidecar/tokenStoreTypes.ts carry what their survivors used
  - 20 steamcm_* channels and steamlib_apply_refresh are unregistered (P-11): no rustInvoke channel accepts or returns a Steam refresh token
  - steamServicesPortComplete.test.ts pins SC3 (DELETED, FORBIDDEN, KEPT, floor 1200, planted empty walk)
affects: [90-20]

status: complete
commits: 3
plan_head_before: 19df48a9d17fdbdec421590e50a3b8f3cac39510
plan_head_after: d52bd1058a1bb350e09bf33e6cc276418c6ef285
actuals:
  tokens: 16000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A type-only relocation is a `member: true` relocated schedule row (a type is not an export value); a value relocation inside session/ is a plain relocated row"
    - "A channel retired from the transport keeps its crate op: the parity test names the kept ops and the retired ops separately and asserts no arm for a retired one"

key-files:
  created:
    - src/backend/storeManagers/steam/session/leaseClient.ts
    - src/backend/storeManagers/steam/session/sessionTypes.ts
    - src/backend/sidecar/tokenStoreTypes.ts
    - src/backend/__tests__/steamServicesPortComplete.test.ts
  modified:
    - src/backend/storeManagers/steam/session/steamCmTypes.ts
    - src/backend/storeManagers/steam/session/__tests__/leaseClient.test.ts
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/sidecar/sidecarRpc.ts
    - src/backend/sidecar/keyringTokenStore.ts
    - src/backend/sidecar/devSecretVault.ts
    - src-tauri/src/ipc_contract.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/steamcm_dispatch.rs
    - src-tauri/src/steamlib_dispatch.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
  deleted:
    - src/backend/storeManagers/steam/cm/ (SteamCmClient.ts, RustCmClient.ts, liveLeaseClient.ts, rustSteamCm.ts, RustAnonClient.ts, steamCmTypes.ts and its two tests)
    - src/backend/storeManagers/steam/userTypes.ts
    - src/backend/storeManagers/steam/tokenStore.ts
    - src/backend/storeManagers/steam/__tests__/tokenStore.test.ts
    - src/backend/storeManagers/steam/__tests__/frozenErrorConstants.test.ts

key-decisions:
  - "The TS face of the retired owned-apps, personas and redeem channels (getUserOwnedApps, getPersonas, redeemKey on SteamCmClient) is removed with them, as is the licences result type; the parity test keeps driving the four kinds that remain (anon pics, depot key, request code, content servers) and names the four retired kinds (licenses, owned_apps, redeem, personas) with a pinned exercised-case floor of 7, so the fixtures stay for the crate's own replay"
  - "SidecarKeyringTokenStore, KEYRING_SLOT_STEAM_REFRESH_TOKEN and the dev vault's Steam tokenStore member are deleted (the 90-17 carry-over). The keyring and electronUntouched suites exercise the generic SidecarKeyringSlotStore over a stand-in slot (KEYRING_SLOT_STEAMGRID_API_KEY); the humble secret store suite names the Steam slot as a literal wire string. The Rust side still reads the vault's steam-refresh-token key itself (steam_secrets.rs DevVaultSteamTokenSource)"
  - "RUST_STEAMCM_REFRESH and its zod entry (left by 90-18) are retired with the rest of the twenty: the in-process Refresh is steamsvc_refresh, and nothing in TS could call steamcm_refresh"
  - "The bundled-helper guard lives in steamsvc_dispatch.rs now (helper_path_ok moved with its tests, guarded_helper_path applies it to the path the Refresh host is built with). No steamsvc channel carries a helper path, so a TS caller cannot name one; a test pins that the refresh args have no helper field. BUNDLED_HELPER and its OnceLock are deleted from steamcm_dispatch.rs"
  - "CREDENTIAL_REFUSAL_ERESULTS/NAMES, createTokenStoreSlot, UnconfiguredTokenStore and clearOrphanedElectronToken had no production reader after 90-17 and are deleted with their files and tests (bootstrap.test.ts already asserts the legacy-key cleanup is gone)"
  - "unwrapSteamCm is module-private (nothing outside leaseClient.ts names it once the retired kinds left the parity test), so it has no schedule row"

patterns-established:
  - "The generated contract is the proof a token channel is gone: steamServicesPortComplete asserts ipc_contract.rs names no refresh token, and steamcm_dispatch.rs repeats it beside the Debug-redaction test"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SC3 / D-08: cm/ is relocated into session/leaseClient.ts and session/steamCmTypes.ts and deleted; every importer is repointed; the TS-face parity test runs from session/__tests__/leaseClient.test.ts over the same gamelib-steamcm fixtures"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "session/__tests__/leaseClient.test.ts (the lease client unit cases and the Tier 1 golden replay of the 7 kept cases, with the retired kinds named and floored); steamServicesShimSchedule.test.ts (4 relocated rows for the client values); steamAuthSessionPolicy.test.ts Rule M on session/leaseClient.ts"
        status: pass
      - kind: command
        ref: "test ! -e src/backend/storeManagers/steam/cm && ! git grep -nE \"steam/cm/|'\\./cm/|'\\.\\./cm/\" -- 'src/*.ts'; pnpm codecheck"
        status: pass
    human_judgment: false
  - id: D2
    description: "SC3: userTypes.ts and tokenStore.ts are deleted; their survivors moved to session/sessionTypes.ts and sidecar/tokenStoreTypes.ts (relocated member rows 97 and 94); SidecarKeyringTokenStore and the dev vault's Steam token member are removed (90-17 carry-over); the token oracle family is retired"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "keyringTokenStore.test.ts, devSecretVault.test.ts, electronUntouched.test.ts, humbleSecretStore.test.ts, humble/__tests__/secretStore.test.ts, bootstrap.steamcm.test.ts, oracle/steamSvcToken.oracle.test.ts (27 cases retired, manifest and floor in compare mode)"
        status: pass
      - kind: command
        ref: "test ! -e src/backend/storeManagers/steam/userTypes.ts && test ! -e src/backend/storeManagers/steam/tokenStore.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "P-11 / T-90-58: the 20 steamcm_* channels and steamlib_apply_refresh are unregistered (TS constants, RUST_STEAMCM_CHANNELS, zod, the unbounded-channel list, contract, router arms, handlers); the eight kept steamcm channels and the seven steamsvc channels are still registered; no generated args struct names a refresh token"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamCmChannelParity.test.ts (8 kept ops, 20 retired with no constant, allowlist entry or arm); steamLibChannelParity.test.ts; rustInvokeSchemas.test.ts (226 channels, one schema each); tauriShellSource.test.ts (226 router arms); dialogOptionForwarding.test.ts"
        status: pass
      - kind: command
        ref: "pnpm check:ipc-contract; grep -c refresh_token src-tauri/src/ipc_contract.rs (0); cargo test --bin gamelib-shell (1125 passed); cargo test -p gamelib-steamcm -p gamelib-steamlib -p gamelib-steamsvc (all ok)"
        status: pass
    human_judgment: false
  - id: D4
    description: "T-90-59: the bundled-helper guard guards the in-process Refresh host's Mac Steam source (helper_path_ok and guarded_helper_path in steamsvc_dispatch.rs); a refusal test covers a relative path, /bin/sh, a climbing path, a wrong name, an unbundled absolute path, a planted copy under the helper's name and no bundled helper, and a second test pins that SteamsvcRefreshArgs carries no helper field"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "steamsvc_dispatch.rs: the_refresh_host_refuses_any_helper_but_the_bundled_one, the_refresh_args_carry_no_helper_path"
        status: pass
    human_judgment: false
  - id: D5
    description: "T-90-60 / D-22: steamServicesPortComplete.test.ts asserts every SC3 path deleted, the forbidden symbols and the 21 retired channel constants absent from non-test source (comments stripped, refreshToken: scoped to the backend and ipc layers), the crate, ten golden manifests, the steamcm crate and fixtures and the shim files kept, the contract free of a refresh token, the walk at or above the pinned floor 1200 (measured 1295), and a planted empty walk failing; the jest-mock ceiling for the deleted tokenStore suite is removed; pnpm find-deadcode passes"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamServicesPortComplete.test.ts (58 tests); meta/__tests__/backendDiCeilings.test.ts and backendDiCeilingsWiring.test.ts"
        status: pass
      - kind: command
        ref: "pnpm find-deadcode (PASS); pnpm backend-di-ceilings (PASS jestMock=1455)"
        status: pass
    human_judgment: false
---

# Phase 90 Plan 19: cm/, userTypes and tokenStore relocated and deleted; token-carrying channels retired Summary

**SC3's deletion list now holds literally: `cm/`, `userTypes.ts` and `tokenStore.ts` are gone by name, 20 `steamcm_*` channels and `steamlib_apply_refresh` are unregistered so no rustInvoke channel carries a Steam refresh token, and `steamServicesPortComplete.test.ts` pins all of it.**

## Performance

- **Duration:** 31 min
- **Started:** 2026-12-02T10:23:54Z
- **Completed:** 2026-12-02T10:55Z
- **Tasks:** 3
- **Files:** 58 changed across three commits (1,479 insertions, 3,030 deletions)

## Accomplishments

- `session/leaseClient.ts` holds `SteamCmClient`, `createRustCmClient`, `createLiveLeaseClient`, `invokeSteamCm` and `createRustAnonClient`; `session/steamCmTypes.ts` was `git mv`'d from `cm/`. Depot, bridge, metadata and requirements code import from `session/`. The two cm tests became one `leaseClient.test.ts` over the same `gamelib-steamcm` fixtures.
- `session/sessionTypes.ts` (`AuthSessionReason`, `AuthSessionRefusal`, `AcquireAuthenticatedOpts`, `AuthenticatedLease`, `OpenAuthenticatedLease`) and `sidecar/tokenStoreTypes.ts` (`TokenStore`, `TokenReadOutcome`, `TokenUnreadableReason`, `readTokenOutcome`) carry what the two deleted files' survivors used. Eleven schedule rows were added (five value rows for the client, six type-member rows; `deletedBy` 90.2, 94 or 97 from the last caller).
- P-11: the twenty `steamcm_*` channels and `steamlib_apply_refresh` are out of the TS constants, `RUST_STEAMCM_CHANNELS`, the zod table, the unbounded-channel list, the generated contract, `rust_dispatch.rs` and the `rpc_*` handlers (226 channels, 226 router arms). The crate ops stay for the CLI and the in-process callers.
- The 90-17 carry-over is closed: `SidecarKeyringTokenStore`, the Steam keyring slot constant and the dev vault's `tokenStore` member are deleted, and so are the dead `TOKEN_STORE_KEY`, `CREDENTIAL_REFUSAL_*`, `createTokenStoreSlot` and `clearOrphanedElectronToken`.
- The token oracle family (27 cases) is retired through `retiredCases`; its goldens and MANIFEST stay for the Rust replay.
- `pnpm find-deadcode` now passes: the three pre-existing knip findings (`GOLDEN_ROOT`, `RustScript`, `RustSteamSvcChannel`) are unexported and `GoldenCase` (unused after the token oracle retired) is deleted.

## Task Commits

1. **Task 1 (tracer):** `83705776d` feat(90-19): cm/ relocated into session/leaseClient.ts and deleted by name
2. **Task 2:** `fda6d16c8` feat(90-19): userTypes.ts and tokenStore.ts relocated and deleted; the token and policy rustInvoke channels retired
3. **Task 3:** `d52bd1058` test(90-19): steamServicesPortComplete pins SC3 and the retired token channels

The tracer gate ran with `human_verify_mode` at its default and an automated-only `<verify>`: codecheck, `leaseClient.test.ts`, the schedule and cm port-complete suites and the steam and sidecar jest suites were run end to end on the proven slice and passed before Task 2 began (only the known `valveClient` symlink failure).

## Decisions Made

See `key-decisions`. For 90-20: `steamServicesPortComplete.test.ts` is the gate to cite for SC3; the helper guard now sits in `steamsvc_dispatch.rs`; the schedule rows for the relocated survivors carry `deletedBy` 90.2 (`invokeSteamCm`), 94 (the token-store types) and 97 (the client, the lease types).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The electronUntouched digest gate and the HEAD-identity gate**
- **Found during:** Task 2
- **Issue:** `electronUntouched.test.ts` imported `SidecarKeyringTokenStore` and `createTokenStoreSlot`, both deleted, and `gameDetailsImportGate` pins its sha256 (Gate 8); `appShellImportGate` Gate 6 compares it to the HEAD blob.
- **Fix:** The byte-identity proofs now construct `SidecarKeyringSlotStore` over a stand-in slot (same four operations, same success and failure scripts, same `configStore` snapshot assertions); the one seam proof that built `createTokenStoreSlot` and its synthetic-source case (g) were removed with their subject. Gate 8 re-pinned under its documented procedure with a dated entry and the prior digest. Gate 6 only passes once the edit is committed (it passed after the Task 2 commit).
- **Files modified:** `sidecar/__tests__/electronUntouched.test.ts`, `sidecar/__tests__/gameDetailsImportGate.test.ts`
- **Commit:** `fda6d16c8`

**2. [Rule 3 - Blocking] The Humble `secretStore` dual-build gate forbade any `backend/sidecar` text**
- **Found during:** Task 2
- **Issue:** `humble/__tests__/secretStore.test.ts` asserted the source names no `backend/sidecar`; `TokenReadOutcome` now lives in `sidecar/tokenStoreTypes.ts` (the plan's relocation).
- **Fix:** The gate now forbids every `backend/sidecar` reference except the one type-only import of `tokenStoreTypes`, and asserts that import is present.
- **Commit:** `fda6d16c8`

**3. [Rule 3 - Blocking] Count and parity gates that named the retired channels**
- **Found during:** Task 2
- **Issue:** `rustInvokeSchemas` (247 channels), `tauriShellSource` (247 router arms), `steamCmChannelParity` (all 28 crate ops are channels), `steamLibChannelParity` (the crate OPS equal the channels), `dialogOptionForwarding`'s unbounded list and the shell's channel list named them.
- **Fix:** 247 to 226 in both counts with dated comments; `steamCmChannelParity` names the eight kept ops and the twenty retired ops and asserts no constant, allowlist entry or arm for a retired one; `steamLibChannelParity` carries `RETIRED_OPS = ['steamlib_apply_refresh']`.
- **Commit:** `fda6d16c8`

**4. [Rule 3 - Blocking] The Task 1 parity test drove channels Task 2 retires**
- **Found during:** Task 2
- **Issue:** The Tier 1 golden replay drove `licenses`, `owned_apps`, `redeem` and `personas` through the TS client.
- **Fix:** As the plan allowed, the face members and result types were removed with their channels and the replay names the four retired kinds with an exercised-case floor (7). Fixtures and goldens are untouched.
- **Commit:** `fda6d16c8`

**5. [Rule 2 - Missing functionality] Knip findings the plan's Task 3 acceptance needs resolved**
- **Found during:** Task 3
- **Issue:** `pnpm find-deadcode` reported `TOKEN_STORE_KEY` (exposed by the deletion) plus the three findings logged by 90-15 (`GOLDEN_ROOT`, `RustScript`, `RustSteamSvcChannel`) and `GoldenCase` (exposed by the token oracle retirement).
- **Fix:** Deleted `TOKEN_STORE_KEY` and `GoldenCase`; unexported the other three. The ratchet baseline was not raised.
- **Commit:** `fda6d16c8`

### Process note

My first Task 2 commit ran with only the four deletions staged (an unquoted file list did not word-split under zsh, so the `git add` failed and the next command committed what the index held). I caught it from the stat line, undid that commit with `git reset --soft HEAD~1` (my own commit, tree untouched, no other ref moved), staged the full list and recommitted. The pre-commit hook then caught an unformatted `sidecarTransport.ts`, which I formatted and restaged. The final history has three plan commits.

### Not done, by design

- No live run. The plan has no human-verify checkpoint. The first live Refresh, sign-in, redeem and guided install through the shims belong to the Phase 90 close-out (90-20); nothing here claims they were exercised.
- The bundled-helper guard validates the path the shell hands the Refresh host (absolute, no `..`, named `steam-bridge-helper`, present on disk and resolving to the bundled file). In production the candidate and the bundled file are the same path, so the guard's job is shape and existence; the property that matters (TypeScript cannot name a helper) is structural and pinned by the args test.

## Known Stubs

None. Nothing created here renders a placeholder or an empty value into the UI.

## Threat Flags

None new. T-90-58 (a token-carrying channel left registered) is mitigated by the unregistration plus `steamServicesPortComplete` asserting the contract names no refresh token. T-90-59 by the helper guard moved to the Refresh host with its refusal test. T-90-60 by the port-complete gate with its floor and planted empty walk.

## Verification

- `pnpm codecheck`: clean. `pnpm check:ipc-contract`: up to date. `pnpm find-deadcode` and `pnpm backend-di-ceilings`: PASS.
- `cargo test --bin gamelib-shell`: 1125 passed. `cargo test -p gamelib-steamcm -p gamelib-steamlib -p gamelib-steamsvc`: all ok.
- `cargo clippy --bin gamelib-shell -- -D warnings`: the same 12 pre-existing errors in untouched files, none in a file this plan touched. `cargo fmt --check`: only the generated `src/ipc_contract.rs`, as before.
- `pnpm exec jest src/backend src/common meta`: failures are the known pre-existing set only: `steamLibPortComplete` D-30, `humbleFixtureRedaction` and `realCapture`, `valveClient` symlink, `iconGeometry` darwin sips, `rustTestWorkflow` conditional-step. `fakeHomeIsolation` and `callbackRegistryHost` failed once while the cargo and knip runs competed for the machine and pass alone.

## Self-Check: PASSED

- FOUND: src/backend/storeManagers/steam/session/leaseClient.ts, session/sessionTypes.ts, session/steamCmTypes.ts, src/backend/sidecar/tokenStoreTypes.ts, src/backend/__tests__/steamServicesPortComplete.test.ts
- ABSENT (as required): src/backend/storeManagers/steam/cm, userTypes.ts, tokenStore.ts
- FOUND commits: 83705776d, fda6d16c8, d52bd1058
