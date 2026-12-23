---
phase: 99-sidecar-deletion
plan: 12
subsystem: testing
tags: [jest, meta, source-rules, sidecar-deletion, rust]

requires:
  - phase: 99-sidecar-deletion
    provides: 99-TEST-BASELINE.md case counts; the pre-phase removal of seamBranchParity
provides:
  - meta/__tests__/rustSourceRules.test.ts, the one home of the source rules that outlive the port gates
affects: [99-13, 99-15]

tech-stack:
  added: []
  patterns:
    - 'Table-driven source rules: roots, floor, files that must be read, needles with a planted line each'

key-files:
  created:
    - meta/__tests__/rustSourceRules.test.ts
  modified:
    - meta/testUtils/infoPortGate.ts
    - meta/knip-baseline.txt
    - meta/bridgeCensus.ts
    - meta/__tests__/itadKeyDefine.test.ts
    - src-tauri/crates/README.md
    - src-tauri/crates/gamelib-gog/tests/http_requests.rs
    - src-tauri/crates/gamelib-log/tests/fixtures/golden/NOTES.md
    - src-tauri/crates/gamelib-steambridge/src/bottle/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/bottle/session_end.rs
    - src/backend/__tests__/test_data/gateLiterals92.2.md
  deleted:
    - src/backend/__tests__/depotPortComplete.test.ts
    - src/backend/__tests__/downloadPortComplete.test.ts
    - src/backend/__tests__/engineWinePortComplete.test.ts
    - src/backend/__tests__/gogPortComplete.test.ts
    - src/backend/__tests__/humblePortComplete.test.ts
    - src/backend/__tests__/infoPortComplete.test.ts
    - src/backend/__tests__/launchPortComplete.test.ts
    - src/backend/__tests__/legendaryPortComplete.test.ts
    - src/backend/__tests__/loggerPortComplete.test.ts
    - src/backend/__tests__/nativeSeamPortComplete.test.ts
    - src/backend/__tests__/nilePortComplete.test.ts
    - src/backend/__tests__/scannerPortComplete.test.ts
    - src/backend/__tests__/shortcutsPortComplete.test.ts
    - src/backend/__tests__/sideloadPortComplete.test.ts
    - src/backend/__tests__/signInPortComplete.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src/backend/__tests__/steamCmPortComplete.test.ts
    - src/backend/__tests__/steamFilesPortComplete.test.ts
    - src/backend/__tests__/steamInstallPortComplete.test.ts
    - src/backend/__tests__/steamLaunchPortComplete.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/steamPollsPortComplete.test.ts
    - src/backend/__tests__/steamServicesPortComplete.test.ts
    - src/backend/__tests__/storeHostPortComplete.test.ts
    - src/backend/__tests__/gogGateLiterals.test.ts
    - src/backend/__tests__/nileGateLiterals.test.ts
    - src/backend/__tests__/jestGlobalSetup.test.ts
    - src/backend/__tests__/plainTextInterpolationCensus.test.ts
    - src/backend/__tests__/runnerCallSites.test.ts
    - src/backend/logger/__tests__/forwarder.test.ts
    - src/backend/logger/__tests__/forwarderCalibration.test.ts
    - src/backend/logger/__tests__/forwarderGolden.test.ts
    - src/backend/logger/__tests__/logPrefixParity.test.ts
    - src/backend/logger/__tests__/loggerWriters.test.ts
    - src/backend/logger/__tests__/targetWriter.test.ts
    - src/backend/sidecar/__tests__/phase70PassthroughCensus.test.ts
    - src/backend/sidecar/__tests__/structuralContainment.test.ts
    - src/backend/sidecar/__tests__/testContainment.test.ts
    - src/backend/testUtils/portSliceGate.ts

key-decisions:
  - 'Live rules that were on neither the keep list nor the dead list were kept, not dropped (listed below)'
  - 'The eight exports of src/backend/logger/forwarder.ts that only the deleted logger tests imported are baselined in knip, because the plan leaves src/backend/logger sources alone'

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: 'The source rules that still matter are enforced by one Meta rule file, each shown able to fail'
    requirement: RET-03
    verification:
      - kind: unit
        ref: 'pnpm exec jest --selectProjects Meta --runTestsByPath meta/__tests__/rustSourceRules.test.ts (99 passed)'
        status: pass
      - kind: other
        ref: 'planted violations in the tree: every rule case and every flag case went red, then restored'
        status: pass
    human_judgment: false
  - id: D2
    description: 'The 24 port gates, the 14 remaining dead-code tests and portSliceGate.ts are gone and the tree stays green'
    requirement: RET-03
    verification:
      - kind: unit
        ref: 'jest Meta: 2937 passed, 28 skipped, 0 failed'
        status: pass
      - kind: unit
        ref: 'jest Backend + Common: 1 failure (tauriShellSource), fixed; its suite and the three other infoPortGate shim users re-run: 351 passed'
        status: pass
      - kind: other
        ref: 'pnpm codecheck; pnpm find-deadcode (PASS, 307 baselined)'
        status: pass
    human_judgment: false

duration: 2h54m
completed: 2026-12-23
status: complete
actuals:
  tokens: 176717
  tasks: 3
  commits: 4
plan_head_before: 7b98621a5da79b455a74fbf4636e3cd35a1114aa
plan_head_after: 5ee11e7f18f2a6fb481e10d8d93ceea1c9515e1c
---

# Phase 99 Plan 12: Lift the live source rules, delete the finished gates Summary

**The source rules that still apply now live in `meta/__tests__/rustSourceRules.test.ts` (99 cases); 39 files (38 test files with 2901 baseline cases, plus `portSliceGate.ts`) are deleted.**

## Performance

- **Duration:** 2h54m wall clock (includes long test runs)
- **Started:** 2026-12-23T06:58:07Z
- **Completed:** 2026-12-23T09:52Z
- **Tasks:** 3
- **Files:** 1 created, 10 modified, 39 deleted
- `actuals.tokens` is chars/4 over the whole diff; almost all of it is deleted lines.

## Task Commits

1. **Task 1: Steam bridge crate rules (tracer)** - `eb36343bc3` (test)
2. **Task 2: the other live rules** - `a2b7293329` (test)
3. **Task 3: delete the gates and dead tests** - `51abfdb604` (test)
4. **Correction to the orphaned literal table's header** - `5ee11e7f18` (docs)

## Rules to keep, and where each now is

| Plan item | Case title in `rustSourceRules.test.ts` |
| --- | --- |
| steambridge crate rules | `gamelib-steambridge starts no process, kills nothing and removes no tree by hand`; `one logon-permitted path in gamelib-steambridge` |
| bottle module rules | `gamelib-steambridge/src/bottle names no spawn seam and no file removal` |
| steamInstall removal, `block_on`, facade | `gamelib-steaminstall has no remove_dir_all, asyncapi::block_on or steamcm sync facade` |
| steamPolls hold symbols and hold file | `no restart-hold or re-arm symbol ...`; `only the D-12 migration and the profile path name steam_restart_hold` |
| steamServices refresh token | `no refresh token in the generated contract or the argument decoders` |
| steamLib repository write | `no TypeScript writes the Steam library or sync store` (still matchable: the renderer declares `steamLibraryStore`) |
| info ITAD define and coverage file | `no TypeScript defines the ITAD key or reaches what a crate owns`; `wiring the shell must keep > the ITAD priced-country list ...` |
| scanner fixtures and patterns | `the permanent scanner regression fixtures`; `no TypeScript runs an objdump binary`; `the bridge census does not name objdump`. The parser names (`parsePeSectionNames` and the rest) are dead: their TypeScript is gone |
| logger shell names | `the shell names no retired shell log file or forwarder` |
| 14 rollback flags | `retired rollback flags` (`RETIRED_FLAGS`, length asserted) |
| golden manifests | `every golden family carries a MANIFEST.json` |

## Live rules kept beyond the plan's list

These were on neither list. They are kept, as the dispatch notes required.

- `gamelib-steamcm installs no private tracing subscriber` (logger gate)
- `the TypeScript wire contract has no refreshToken key` (steamServices gate)
- `no TypeScript defines ...` also forbids `catalog.gog.com` and `areweanticheatyet.json` (info gate)
- `wiring the shell must keep > the one-time SteamGridDB plaintext key migration runs at boot` (info gate)
- `storeTable.json keeps the rows the shell opens` (33 rows the port gates pinned)
- `OTHER_RETIRED_FLAGS`: the info gate's slice switches, the Steam-stack and scanner switch names, and one `GAMELIB_<SLICE>` name per slice in `nativeChannels.json` (nativeSeam gate)

## Fate of each deleted file

Case counts are from `99-TEST-BASELINE.md`. "Rules" means `rustSourceRules.test.ts`. Deleted-path lists and censuses of TypeScript identifiers are dead everywhere: the tree they scanned is gone.

| File | Cases | Fate and reason |
| --- | --- | --- |
| depotPortComplete | 56 | Flag names to Rules; paths dead; package and patch checks to 99-15 |
| downloadPortComplete | 58 | `GAMELIB_DOWNLOADS_TS` to Rules; rest dead |
| engineWinePortComplete | 339 | `GAMELIB_ENGINE`, `GAMELIB_WINE` and store rows to Rules; rest dead |
| gogPortComplete | 108 | `GAMELIB_GOG_TS` and store rows to Rules; fixtures are held by the Rust replays |
| humblePortComplete | 109 | `GAMELIB_HUMBLE` and store rows to Rules; rest dead |
| infoPortComplete | 198 | ITAD, coverage file, host names, migration wiring, store rows and switches to Rules; SteamGridDB schema and channel registrations are guarded by `nativeChannelOwnership` |
| launchPortComplete | 278 | `GAMELIB_LAUNCH`, `GAMELIB_KNOWNFIX` and the two pci.ids store rows to Rules; rest dead |
| legendaryPortComplete | 105 | `GAMELIB_LEGENDARY_TS` and store rows to Rules; rest dead |
| loggerPortComplete | 45 | Shell names, steamcm subscriber and `GAMELIB_LOGGER` to Rules; TS file-write rules dead |
| nativeSeamPortComplete | 491 | Per-slice switch names to Rules; channel ownership guarded by `nativeChannelOwnership` |
| nilePortComplete | 90 | `GAMELIB_NILE_TS` to Rules; rest dead |
| scannerPortComplete | 14 | Fixtures, objdump and switch names to Rules; parser names dead |
| shortcutsPortComplete | 49 | `GAMELIB_SHORTCUTS` to Rules; rest dead |
| sideloadPortComplete | 34 | `GAMELIB_SIDELOAD_TS` to Rules; rest dead |
| signInPortComplete | 51 | `GAMELIB_SIGNIN_TS` to Rules; rest dead |
| steamBridgeInstallPortComplete | 130 | Crate, bottle, logon and manifest rules to Rules; the `notify.install.finished` TS census dead |
| steamCmPortComplete | 25 | Switch names to Rules; five npm packages and patch checks to 99-15 |
| steamFilesPortComplete | 19 | Switch names to Rules; `@node-steam/vdf`, `steam-shortcut-editor` to 99-15 |
| steamInstallPortComplete | 85 | Crate and manifest rules to Rules; retired channel names and TS census dead |
| steamLaunchPortComplete | 171 | Retired TS names and import census dead |
| steamLibPortComplete | 30 | Store-write rule to Rules; mirror-write and identifier censuses dead |
| steamPollsPortComplete | 32 | Hold rules and switch name to Rules; TS and `reg query` censuses dead |
| steamServicesPortComplete | 52 | Token and manifest rules to Rules; `steam-user`/`steam-session` specifiers to 99-15 |
| storeHostPortComplete | 70 | `GAMELIB_STORE` to Rules (tests included, as before); `conf` import check to 99-15 |
| gogGateLiterals | 34 | Dead: literals for a finished live gate |
| nileGateLiterals | 20 | Dead: literals for a finished live gate |
| jestGlobalSetup | 16 | Dead: guards the Backend jest project that 99-13 deletes |
| plainTextInterpolationCensus | 2 | Dead: empty census, scanned tree gone; `gamelib-i18n` goldens cover the text |
| runnerCallSites | 1 | Dead: one type literal |
| logger/forwarder | 37 | Dead: the TS logger has no caller; `gamelib-log` goldens cover the format |
| logger/forwarderCalibration | 3 | Dead: same |
| logger/forwarderGolden | 58 | Dead: same |
| logger/logPrefixParity | 3 | Dead: same; its only TS side is `logger/constants.ts` |
| logger/loggerWriters | 6 | Dead: same |
| logger/targetWriter | 36 | Dead: same |
| sidecar/seamBranchParity | 0 | Already gone before this phase (`d8bef8ec52`) |
| sidecar/structuralContainment | 21 | Dead: guards the Backend jest project that 99-13 deletes |
| sidecar/testContainment | 23 | Dead: same |
| sidecar/phase70PassthroughCensus | 2 | Dead: one removed identifier |
| testUtils/portSliceGate.ts | none | Helper with no importer left |

## For later plans

- **99-13 (or whichever plan deletes `src/backend/logger/`):** remove the eight `exports	src/backend/logger/forwarder.ts	LOG_*` lines from `meta/knip-baseline.txt` in the same commit, or the ratchet fails.
- **99-13:** between this plan and that one, the Backend jest containment (`jest.setupContainment.ts`) has no guard test. Comments in it and in `jest.globalSetup.js` still name the deleted tests.
- **99-15 (`nodeRetired`):** `lzma`, `zstddec`, `lzma-native`, `patches/lzma.patch`, `patches/steam-user.patch`, the steamCm gate's five packages, `@node-steam/vdf`, `steam-shortcut-editor`, the `conf` import, and the `pnpm-workspace.yaml` patch entries.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `tauriShellSource` rejected the new file for naming `main.rs`**
- **Found during:** Task 3 (first Backend run)
- **Issue:** only the shell-source helper may name the shell's entry file, so Task 2's commit left that one Backend case red
- **Fix:** the rule file reads `src-tauri/src/native_router.rs` as its shell anti-vacuity file
- **Commit:** `51abfdb604`

**2. [Rule 3 - Blocking] knip ratchet failed after the deletions**
- **Found during:** Task 3
- **Fix:** removed the six functions and two types of `meta/testUtils/infoPortGate.ts` that only deleted gates used; baselined the eight `forwarder.ts` exports
- **Commit:** `51abfdb604`

**3. [Rule 1] `rustSourceRules.test.ts` had two cases per duplicated flag name**
- **Found during:** Task 2 planting
- **Fix:** a slice name already in `RETIRED_FLAGS` keeps its stricter rule there only
- **Commit:** `a2b7293329`

**Total deviations:** 3 auto-fixed (2 blocking, 1 bug). No scope change.

## Issues Encountered

- `graphify update .` was skipped: the worktree has no `graphify-out/`.
- The worktree had no `node_modules`; `pnpm install --frozen-lockfile` was run.
- Reverting a plant with `git checkout` ran the husky `post-checkout` hook, which downloaded helper binaries into the gitignored `public/bin/`. Later plants were restored from saved bytes.

## Left as they are

- `src/backend/__tests__/sharedBridgeBottleRetired.test.ts:13` and `src/backend/info/__tests__/fixtureRedaction.test.ts:49` still compare themselves to a deleted gate in a comment. Parallel plans move those files, so they were not edited.
- `src/backend/__tests__/test_data/gateLiterals92.2.md` now has no reader. The plan does not name it, so it was kept and its header says so.
- `src/common/testUtils/stripSourceComments.ts` and its test mention `structuralContainment.test.ts` as history.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

99-13 and 99-15 can proceed, with the carry-forward items above.

## Self-Check: PASSED

- `meta/__tests__/rustSourceRules.test.ts` exists.
- The 39 files listed as deleted match `git diff --diff-filter=D` since the base, and none is on disk.
- Commits `eb36343bc3`, `a2b7293329`, `51abfdb604`, `5ee11e7f18` are ancestors of HEAD.
