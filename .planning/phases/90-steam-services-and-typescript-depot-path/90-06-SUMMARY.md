---
phase: 90-steam-services-and-typescript-depot-path
plan: 06
subsystem: testing
tags: [oracle, golden, refresh, client-setup, steam, jest, rust-port]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-01 steamServicesOracle harness (scripted rustInvoke, recordStep, manifest floors, fake HOME, pinned clock)
provides:
  - golden/refresh (42 cases) recorded from refresh(deps) and rustRefresh.ts over a real SteamUser, RustCmClient, stores, installed maps and library mirror
  - golden/client_setup (23 cases) recorded from ensureSteamClientReady and startGuidedClientInstall, with the installer never spawned
affects: [90-09, 90-10, 90-13, 90.2]

actuals:
  tokens: 112600
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "The Refresh input (P-04) is the case step `input`: nativeSteamRoot, bottleSteamappsRoot, readyBridgeBottles, per-app bridgeSteamappsRoots, nativeInstallsInFlight and the library app ids, resolved by the same TS resolvers the shim calls"
    - "A backfill leg (P-03) is set by position after the step closes: the calls between the last steamcm_refresh and steamlib_apply_refresh. A Mac Steam attempt that fell back to CM is not a backfill"
    - "A guided-install spawn, openExternal and downloadFile are recorded as step `outcomes` (call + args); only the recorder runs, nothing is executed"
    - "Case-driven hermetic probes: graceful-fs existsSync is spied only for the fixed install-probe paths (answered and recorded by the case, home spelled <HOME>); every other call hits the fake HOME"

key-files:
  created:
    - src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts
    - src/backend/__tests__/oracle/steamSvcClientSetup.oracle.test.ts
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/
  modified: []

key-decisions:
  - "Floors are the recorded counts: REFRESH_FLOOR 42 and CLIENT_SETUP_FLOOR 23, each equal to its MANIFEST floor (the plan asked for at least 22 and 17)"
  - "The two steamfiles_* reads the installed maps make are answered by a small TS reader over the seeded files and are NOT recorded in `rust`; their effect is the installState inside the steamcm_refresh arguments, and the ACFs, vdf and bottle files are in seed.files"
  - "The bundled bridge allowlist is replaced by a fixed two-id list (jest.spyOn on seedIds) so a data edit to the bundled file does not rewrite every golden"
  - "Seed file text that names a path (libraryfolders.vdf) spells the fake HOME as <HOME>; the Rust replay must substitute its real home when it writes the file"

patterns-established:
  - "Refresh cases carry the D-12 tags: refresh-during-install, update-badge, crash-boot-reconcile, mac-steam-managed (and sign-in for the logon-rejected and login-grant cases); client_setup cases are refresh-during-install"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "golden/refresh pins the grant matrix (user-refresh, store-exit acquires as user-refresh, login), the deferral and the open session, the two refusals with their emits and restoreLocal reconcile, the owned-apps and transport failures, sync-failed from the apply and from the inputs read, the after-refresh reconcile with the in-flight set, and the steam_metadata stale skip (unchanged, changed by a TS write, deep-equal rewrite, new appId, new appId written by TS)"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/refresh pins the Mac Steam source (ok, nine fallback reasons, no reason, other kind, transport, inputs read, no persisted SteamID, path off, no grant, apply failure not a fallback), the bridge backfill (leg backfill, before the apply, fail-soft), the Phase 17 bottle map and the known-fix mac32 list"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/client_setup pins readiness per platform with its setup-required payloads, the blank win32 path, a non-numeric appId rejected with no event and no probe, and the guided install argv per platform (win32 PowerShell Start-Process -Verb RunAs, darwin open of the dmg, linux openExternal(STEAM_DOWNLOAD_URL) and no spawn), the progress sequence with its clamp, the already-downloaded skip and every failure; every recorded URL is https and no spawn is the installer itself"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcClientSetup.oracle.test.ts"
        status: pass
    human_judgment: false

duration: 13min
completed: 2026-12-02
status: complete
plan_head_before: 01a6a8a4f4ddfeedf3effeeef552181012175a8b
plan_head_after: 7d33590669507b44dbfe723a61920c7f7b78393e
commits: 3
---

# Phase 90 Plan 06: Refresh and client setup goldens Summary

**65 goldens recorded from the TypeScript Refresh orchestration (42) and the guided Steam-client setup (23), so the Rust ports in 90-09, 90-10 and 90-13 replay recorded inputs, call orders, metadata races and installer argv instead of hand-typed expectations.**

## Performance

- **Duration:** 13 min (2026-12-02T04:18:08Z to about 04:31Z, plus SUMMARY)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 69 changed (2 TypeScript oracle tests, 67 golden fixtures)

## Accomplishments

- **golden/refresh (42):** the tracer (`granted-cm-one-native`: grant armed with `action-icons-refresh-button`, one native ACF, the call order `steamcm_session_acquire, steamcm_licenses, steamcm_refresh, steamlib_apply_refresh, steamcm_session_release`, emits `syncing` then `idle`, metadata and ExecResult). Then the grants (`store-exit-acquires-user-refresh`, `login-grant`), the no-logon paths (`deferred-no-grant-no-session`: restoreLocal reconcile, `idle`, null; `open-session-reused`), refusals (`refused-client-not-ready`, `refused-logon-rejected`: restoreLocal reconcile plus the `logon-rejected` emit and the `expired` verdict outcome), `no-steamid`, `not-a-rust-lease`, `owned-apps-failed`, `transport-failure`, `apply-throws-sync-failed`, `inputs-read-fails-sync-failed`, `needs-reconcile-after-refresh`, five metadata stale-skip cases, the Mac Steam source (`mac-steam-source-ok`, nine `mac-steam-fallback-<reason>`, `-without-reason`, `-other-kind`, `-transport`, `-inputs-read`, `mac-steam-no-persisted-steamid`, `mac-steam-path-off`, `mac-steam-no-grant-never-attempted`, `mac-apply-failure-not-a-fallback`), the bridge backfill (`bridge-bottle-backfill`, `-fails-soft`), `bottle-installed-map`, `known-fix-mac32` and `install-in-flight`.
- **golden/client_setup (23):** `ready`, `needs-install` and `needs-launch` for darwin, linux and win32, `blank-steam-path-win32`, `non-numeric-appid` (five hostile ids, no event, no probe), `guided-darwin`, `guided-win32`, `guided-linux-link-out`, `guided-download-fails`, `guided-spawn-fails`, and the variants `guided-win32-spawn-throws`, `guided-darwin-spawn-fails`, `guided-darwin-download-fails`, `guided-{darwin,win32}-already-downloaded`, `guided-win32-progress-clamped`, `guided-linux-link-out-fails`.
- In-test assertions (not only the compare) pin each acceptance line: the tracer's emits and `installState.native`/`bridgeAllowlist`; the stale-skip metadata holds the TS write; only the backfill cases hold `leg: 'backfill'` and only on `steamcm_product_info`; the backfill sits between the refresh and the apply; the win32 argv; every URL is `https://`; no spawn is anything but `open` or `powershell`.

## Task Commits

1. **Task 1 (tracer): one granted CM Refresh recorded end to end** - `09929fed4`
2. **Task 2: the rest of golden/refresh** - `497f22f1a`
3. **Task 3: golden/client_setup** - `7d3359066`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default `end-of-phase` mode, automated-only verify): it passed in compare mode before expansion.

## Verification

- `pnpm exec jest --runTestsByPath` over both new oracle tests in compare mode (`GAMELIB_WRITE_STEAMSVC_GOLDEN` unset): 2 suites, 83 tests, passing. Over every `steamSvc*` oracle plus the harness test: 11 suites, 307 tests, passing.
- Manifests with `count == floor`: refresh 42/42, client_setup 23/23.
- `npx prettier --check` over both TypeScript files (the fixture folders are prettier-ignored since 90-01); `npx eslint` clean; `tsc --noEmit` reports nothing in the new files. No golden string holds a machine path (`/Users`, `/var/folders` scanned).

## Decisions Made

See `key-decisions` above. All goldens were recorded by the TypeScript under `GAMELIB_WRITE_STEAMSVC_GOLDEN=1`; nothing is hand-typed and nothing is recorded from Rust.

## D-18 candidates

Wrong-looking behaviours recorded as they are. The Rust plan that copies each one files the todo.

| Case | What looks wrong | Suggested severity |
| ---- | ---------------- | ------------------ |
| `refresh--bridge-bottle-backfill` (backfill-before-apply order) | The launch-target backfill runs BEFORE the apply and writes app 10's `steam_metadata` (a `bridge.launchTarget`), so the Refresh's own metadata update for app 10 is then stale-skipped. A Refresh that needs to update a bridge title's metadata loses that update on exactly the Refresh that backfills it. | medium |
| `refresh--apply-throws-sync-failed` | The `steam_metadata` updates are written under the capture lock BEFORE `steamlib_apply_refresh`, so when the apply rejects, the metadata is already changed while the library is not and the Refresh reports `sync-failed`. | medium |
| `refresh--owned-apps-failed`, `-transport-failure`, `-not-a-rust-lease` | A failed op returns an ExecResult `{stdout:'', stderr: <detail>}` while a refused logon or a deferral returns `null` and an apply failure throws: three different failure shapes for the caller. The stderr carries `String(err)` (`Error: rustInvoke timed out`). | minor |
| `refresh--no-steamid` | `refresh()`'s `!client.steamID` branch cannot be reached with a real lease (a Rust lease always has a SteamID object); it is only pinned through a stub. The branch emits `failed` with no preceding `syncing`, unlike `not-a-rust-lease` which emits both. | minor |
| `refresh--mac-steam-fallback-*` | A Mac Steam attempt that falls back emits `syncing` twice (once per path) and builds the inputs twice (two ACF scans). | minor |
| `client_setup--guided-*-already-downloaded` | Any file at the payload path is trusted and launched (`existsSync`), so a truncated payload left by a failed download is opened on the next attempt; the failure cases leave nothing cleaned up. | medium |
| `client_setup--non-numeric-appid` | An invalid appId answers `status: 'needs-install'` with `ready: false` and an `error`. A caller that branches on `status` and not on `error` would open the install flow for a bad id. | minor |
| `client_setup--guided-download-fails` | The `error` progress frame carries the bytes downloaded so far and `percent: 0`, while the running frames before it carried a real percent. | minor |

## Notes for 90-09 / 90-10 / 90-13 (the Rust ports)

- Case shape: `seed.files` is `{ <path relative to HOME>: text }`; `libraryfolders.vdf` text names its library as `<HOME>/...` (substitute the real home when writing). `seed.config` is the parsed `steam_store/config.json`, `seed.metadata` the parsed `store_cache/steam_metadata.json` (with its `__internal__` and `__timestamp` keys) after seeding, `null` when none.
- A refresh step's `input` is the resolved roots and in-flight set; its `result` is `{ exec, metadata }` where `exec` is the ExecResult, `null` (refusal or deferral) or `{ rejected: <message> }`, and `metadata` is the parsed `steam_metadata` file after the step. The library mirror before the call is `libraryAppIds` in `input` and `previousGames` in the `steamcm_refresh` arguments; the scripted owner answers revs 2, 3, ... (the mirror is seeded at rev 1).
- `steamfiles_*` calls are not in `rust`: the Rust op reads the seeded files itself. `steamlib_apply_refresh` replies echo the entries (every one upserted) with `needsReconcile` as the case names; `steamlib_reconcile` replies change nothing.
- A `release` outcome on `no-steamid` and `not-a-rust-lease` is the stub lease's release (no Rust call: the lease was never a Rust lease).
- client_setup: the spawn argv, `openExternal` URL and `downloadFile` args are `outcomes` entries in order; the progress frames are `emits`; the darwin and linux install probes are `existsSync` outcomes on the fixed paths (`/Applications/Steam.app`, `/usr/bin/steam`, `<HOME>/.steam/steam`).
- No `deltas.json` exists for either family yet.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The download stub is a `jest.spyOn` of `backend/utils`'s `downloadFile`, not a dep**
- **Found during:** Task 3
- **Issue:** The plan says the stub replaces the network "through the deps the function takes; no module mock". `startGuidedClientInstall` takes `spawnAsync`, `openExternal` and `sendFrontendMessage` as deps, but `downloadSetupPayload` reaches `downloadFile` through an import and takes no downloader.
- **Fix:** `spyOn` of the exported function (a call-count-free replacement, restored after every case), with `spawnAsync` and `openExternal` injected as deps. It is not a `jest.mock`; the 90-04 oracle spies `applySignInVerdict` the same way.
- **Files modified:** `src/backend/__tests__/oracle/steamSvcClientSetup.oracle.test.ts`
- **Commit:** `7d3359066`

**2. [Rule 3 - Blocking] `process.platform` is swapped with `Object.defineProperty`, not `jest.replaceProperty`**
- **Found during:** Task 3
- **Issue:** `jest.replaceProperty(process, 'platform', ...)` throws on restore (`Cannot assign to read only property 'platform'`), failing the suite at teardown.
- **Fix:** the descriptor is replaced and restored by `Object.defineProperty` in a `finally`.
- **Commit:** `7d3359066`

**3. [Rule 2 - Missing critical functionality] The darwin and linux install probe is made hermetic**
- **Found during:** Task 3
- **Issue:** `SteamUser.isSteamClientInstalled` probes `/Applications/Steam.app` and `/usr/bin/steam`; a machine with Steam installed (this operator's) would flip a `needs-install` golden.
- **Fix:** `graceful-fs`'s `existsSync` is spied for exactly the install-probe paths, answered and recorded by the case; every other call is real. The probed paths are now pinned in the goldens.
- **Commit:** `7d3359066`

### Plan-scope notes (not deviations)

- The plan listed `refresh--no-steamid` as a granted-lease case. A real lease always has a SteamID object, so the `!client.steamID` branch is pinned through a stub lease (`stubLease`), alongside a second stub `refresh--not-a-rust-lease` for the `leaseIdOf` guard. Both are recorded with the stub's `release` as an outcome.
- More cases than the floors the plan named (42 and 23 against 22 and 17): one case per Mac fallback reason (the plan asked for it), plus the no-persisted-SteamID, no-grant, inputs-read, backfill fail-soft, new-appId stale-skip and guided-install variants, each a distinct branch of the TS.

## Issues Encountered

- A first Refresh recording labelled the CM-path calls of a Mac-fallback case as `backfill`, because the leg rule started at the FIRST `steamcm_refresh`. The rule now starts at the last one before the apply; the in-test assertion that only `steamcm_product_info` holds a backfill leg keeps it honest.
- `REFRESH_FLOOR` was first set to 44 by a miscount of the case list; the compare guard caught it and the MANIFEST was re-recorded at 42.

## Known Stubs

None.

## Threat Flags

None. The only new surface is test-only code and fixtures; every secret in a golden is the synthetic `fake-refresh-token-0001` and paths are rewritten to `<HOME>`. Threat register: T-90-15 (the recorder injects `spawnAsync` and `openExternal`; no spawn executes; every URL is https, asserted) is mitigated; T-90-16 (the five stale-skip cases pin the compare-and-set P-05 must keep) is mitigated; T-90-SC: no package was installed.

## Next Phase Readiness

90-10 and 90-13 can port the Refresh orchestration and replay golden/refresh through the 90-02 loader, and 90-09 can port the client setup against golden/client_setup. 90.2's live gate items 1-3 (refresh during install, update badge, crash/boot reconcile, Mac Steam managed) can be localised to a case by its tag.

## Self-Check: PASSED

- Created files exist: the two oracle tests and the two MANIFEST.json files.
- Commits exist on HEAD: `09929fed4`, `497f22f1a`, `7d3359066`.
