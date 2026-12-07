---
phase: 89-steam-library-state
plan: 04
subsystem: testing
tags: [oracle, golden, steam, refresh, enrichment, write-sites, jest, fake-home]
status: complete

requires:
  - phase: 89-steam-library-state
    provides: "89-01 oracle harness (withSteamLibOracleProfile, writeOrCompareGolden, manifest floor) and 89-03 steamLibraryTestHandle"
provides:
  - "golden/refresh_apply: 11 cases pinning how applyRustRefreshResult applies a steamcm_refresh result, including the install overlay for state that moved mid-Refresh"
  - "golden/enrichment: 8 cases pinning fetchMetadataIfNeeded (enrichOnce), including install state moving during the fetch"
  - "golden/write_sites: 24 cases pinning write sites 3, 4, 5, 6, 7 and 14 with an existing and an absent entry"
  - "harness: per-step storeWrites and a home-normalised file digest"
affects: [89-05, 89-06, 89-08, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19]

actuals:
  tokens: 14700
  tasks: 3
  commits: 3
plan_head_before: 44a6132d5f6329a6dc17dd2b907b9bd117b3a6e2
plan_head_after: 494dfafe522adadb2d1208b7198a898b66ca9dd8

tech-stack:
  added: []
  patterns:
    - "a Refresh case builds the real inputs (buildRustRefreshInputs over a scripted steamfiles_scan_acfs), moves state while 'the Refresh runs', then applies the scripted result through the real applyRustRefreshResult"
    - "a step records storeWrites (store, op, key, in order) beside the file bytes, so 'one steam_library write' is asserted from the frames and not from a diff"
    - "an oracle run moves the known-fix directories and the notification service inside the profile, so nothing of the recording machine reaches a case"

key-files:
  created:
    - src/backend/__tests__/oracle/steamLibRefresh.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/refresh_apply/
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/enrichment/
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/
  modified:
    - src/backend/testUtils/steamLibOracle/harness.ts
    - src/backend/testUtils/steamLibOracle/__tests__/harness.test.ts

key-decisions:
  - "Floors are the recorded counts: REFRESH_APPLY_FLOOR 11, ENRICHMENT_FLOOR 8, WRITE_SITES_FLOOR 24, each carried by the test and equal to its MANIFEST"
  - "The Refresh cases run buildRustRefreshInputs and applyRustRefreshResult directly (not syncOwnedLibraryRust), so a case controls exactly what lands between the snapshot and the apply and the golden stays small; the steamcm_refresh request itself is not recorded"
  - "A case that records a throw (poll-uninstall-size-not-numeric) says so with throws: true; every other case rethrows, so a wiring error cannot hide as a recorded result"

patterns-established:
  - "Step shape stays input, entryAfter, emits, reply, rust, files, fileSha256; storeWrites is added"
  - "recordFiles(userData, home) digests the exact bytes with the profile root rewritten to <HOME>"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "golden/refresh_apply: the Refresh apply recorded from the TS (install moved, uninstalled, incomplete, unchanged, new, removed, breadcrumb, mac_arch verdict, delisted, twice, 409 entries), each tagged for the D-12 gate"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibRefresh.oracle.test.ts#steam refresh apply oracle"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/enrichment: fetchMetadataIfNeeded recorded from the TS, including install state moving during the fetch and the TS writing no steam_library bytes"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibRefresh.oracle.test.ts#steam enrichment oracle"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/write_sites: sites 3, 4, 5, 6, 7 and 14 recorded from the TS, each with an existing and an absent entry (never fabricated)"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts#steam write sites oracle"
        status: pass
    human_judgment: false
---

# Phase 89 Plan 04: Refresh-apply, enrichment and write-site goldens Summary

**43 goldens recorded from the real TS (11 Refresh applies, 8 enrichments, 24 direct write sites), pinning the install overlay that patches a stale Refresh snapshot and the whole entry enrichment writes unpatched, so the 89-08 field-group merge can be held to them.**

## Performance

- **Duration:** about 50 min (the start time was not captured at the start of the run)
- **Completed:** 2026-11-29
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 4 source files (2 created, 2 modified) plus 117 fixture files under three golden slices

## Accomplishments

- `golden/refresh_apply` (11): `install-moved-during-refresh` (the tracer: the snapshot saw nothing installed, the install landed during the op, the overlay keeps the live install fields), `uninstalled-during-refresh`, `install-incomplete-during-refresh`, `install-unchanged-keeps-rust-fields`, `new-entry`, `entry-removed`, `breadcrumb-carried`, `mac-arch-during-refresh` (Rust's metadata update is skipped as stale: `written 0, staleSkipped 1`), `delisted`, `unchanged-entry` (the same result applied twice leaves identical bytes), `large-library-409` (one `steam_library` write and one `steam_sync` write, 409 `pushGameToLibrary`). Every case is tagged `refresh-during-install`.
- `golden/enrichment` (8): `existing-entry`, `install-moved-during-fetch`, `absent-entry`, `metadata-written-during-fetch` (stale, re-run on the fresh entry, then written), `stale-twice` (nothing written), `delisted`, `no-data`, `fetch-failed`. A test asserts no case stores a `steam_library` frame.
- `golden/write_sites` (24): site 3 `findGameInfo` (store fallback and double miss), 4 `forceUninstall`, 5 `markBridgeGameInstalled` (`install_size: ''`, platform Windows), 6 `markBridgeGameUninstalled` (trailing `done` in both), 7 `seedMacArchFromKnownFix` (seed, already seeded, retraction, each with and without an entry), 14 `pollUninstallOnce` (native, bottle and bridge, each with and without a surviving copy; non-numeric size; forced-Windows cleared; still uninstalling; read unknown; no entry). Every absent-entry case records `entryAfter: null` and no `steam_library` value write.
- Harness additions: `storeWrites` per step (store, op, key; the shell's `__timestamp.<key>` bookkeeping frames are in the list, so a count filters them) and `recordFiles(userData, home)`, which digests the exact bytes with the profile root rewritten to `<HOME>`.

## Task Commits

1. **Task 1 (tracer): the Refresh apply over an install that moved mid-Refresh** - `50623eaba` (test)
2. **Task 2: the rest of refresh_apply and the enrichment slice** - `afb369b48` (test)
3. **Task 3: write sites 3, 4, 5, 6, 7 and 14** - `494dfafe5` (test)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Digest of a file that carries the profile path**
- **Found during:** Task 1
- **Issue:** `steam_library.json` holds the native install path, which sits under the random profile root, so `fileSha256` changed on every run and compare mode failed against its own golden.
- **Fix:** `recordFiles(userData, home)` rewrites the profile root (and its real path) to `<HOME>` in the text before it parses and hashes. `home` is optional, so the 62 poll-event goldens are byte-identical (verified by compare mode and `git status`). A harness test pins that the digest does not move between two profiles.
- **Files modified:** `harness.ts`, `harness.test.ts`
- **Commit:** `50623eaba`

**2. [Rule 2 - Missing critical functionality] Store writes were not recorded**
- **Found during:** Task 1
- **Issue:** the plan asks to assert exactly one `steam_library` write and one `steam_sync` write for 409 entries "in the step's recorded store frames", but the harness kept no frames; a file diff cannot count writes.
- **Fix:** the profile's store root now records frames, `takeRecorded()` returns `storeWrites` (store, op, key, no value), and the three goldens record it per step.
- **Files modified:** `harness.ts`
- **Commit:** `50623eaba`

**3. [Rule 2 - Missing critical functionality] Cases beyond the plan's list**
- **Found during:** Tasks 2 and 3
- **Issue:** the plan lists 8 refresh cases, 3 enrichment cases and at least 16 write-site cases. Without the extra ones, the three install moves the overlay patches (install, uninstall, incomplete) and the cases where nothing moves were not all pinned, and the enrichment stale-retry path was not.
- **Fix:** added `uninstalled-during-refresh`, `install-incomplete-during-refresh`, `install-unchanged-keeps-rust-fields` (refresh); `metadata-written-during-fetch`, `stale-twice`, `delisted`, `no-data`, `fetch-failed` (enrichment); and for write sites the `find-game-info-double-miss`, `known-fix-seed-already-seeded`, `known-fix-retraction-*`, `poll-uninstall-still-uninstalling`, `poll-uninstall-read-unknown` and `poll-uninstall-native-no-entry` cases. Floors are the recorded counts (11, 8, 24).
- **Commits:** `afb369b48`, `494dfafe5`

**Total deviations:** 3 auto-fixed (1 blocking, 2 missing functionality). **Impact:** additive; no plan truth changed.

## D-20 candidates

Recorded as the TS behaves; none was fixed. The Rust plan that copies each files the todo (with `severity:`, `platform:`, `ready:`).

| Case | What looks wrong | Suggested severity |
|------|------------------|--------------------|
| `enrichment--install-moved-during-fetch` | RESEARCH Pitfall 3 confirmed: the entry returned by `steamcm_store_enrich` was built from the snapshot read before the fetch, and `enrichOnce` writes it over the live Map entry. An install that landed during the fetch is reverted (`entryAfter.is_installed` is `false`) and pushed to the renderer. The Refresh path patches this with `overlayLiveInstallState`; enrichment has no such overlay. | medium |
| every enriched `enrichment--*` case (site 2 quirk) | Enrichment sets the Map and pushes, but writes no `steam_library` bytes: the enriched entry reaches `steam_library.json` only when something else persists the Map. `storeWrites` holds a `steam_metadata` write and no `steam_library` one. | minor |
| `enrichment--absent-entry` | For an app that is not in the library, `enrichOnce` still does `library.set(appId, game)` and pushes the entry: an entry is created in the Map from the caller's `current`. | minor |
| `write_sites--poll-uninstall-size-not-numeric` | A surviving copy whose `SizeOnDisk` is not a number makes `getFileSize(Number(...))` throw `TypeError: Invalid number` out of `pollUninstallOnce`, before any write: the badge stays installed, no `done` status goes out, the poll is not stopped. The poll-event handler coerces the same input to `"0 B"` (89-01 candidate), so the two sites disagree. | medium |
| every `write_sites--poll-uninstall-*` case that reads a bottle or bridge root | Resolving the bottle root writes `wineVersion` to `steam_store/config` on the tick (`storeWrites` shows it). A read-only poll tick performs a store write as a side effect of root resolution. | minor |
| `write_sites--poll-uninstall-native-no-entry` | Confirmed absence with no library entry still shows a "Game Uninstalled" notification with an empty title. | minor |
| `refresh_apply--entry-removed` | An entry absent from the result is dropped from the Map and from `steam_library.json` through `library.clear()`, while its `steam_metadata` entry stays. Recorded for a not-installed entry; the code drops an installed one the same way. | minor |

## Known Stubs

None.

## Threat Flags

None. No production code changed. Fixtures carry synthetic appIds and titles and `/fake/...` paths; `normalisePaths` and the digest rewrite map the profile root to `<HOME>`, and a grep over the three slices finds no `/Users`, `/private` or `/var/folders` (T-89-05). The only fixed path outside `<HOME>` is the test deps' `/test-gamelib/home`. Write mode exists only behind `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` in the TS oracle. No package was installed (T-89-SC).

## Verification

- `GAMELIB_WRITE_STEAMLIB_GOLDEN= pnpm exec jest` over `steamLibRefresh`, `steamLibWriteSites`, `steamLibPollEvents` and `harness.test.ts`: 150 passed, run twice (the second run proves the goldens do not move between profiles).
- MANIFEST counts equal floors: `refresh_apply` 11/11, `enrichment` 8/8, `write_sites` 24/24; the plan's `node -e` checks (>= 8, >= 3, >= 16) pass.
- `npx prettier --check` over the two oracle files and the harness files, `tsc --noEmit` and `eslint` over the oracle files: clean. Fixtures are prettier-ignored (89-01).
- `knip` reports nothing for the new files or exports; `fakeHomeIsolation.test.ts`: 7 passed.
- Not run: `iconGeometry.oracle.test.ts` (known unrelated failure, `MANIFEST.json` missing, in `deferred-items.md`).

## Notes for the next plans

- `refresh_apply--large-library-409.json` is about 415 KB (409 entries recorded three times: input, emits and file). It is the one large fixture of the slice.
- The Rust replay needs `input` of each step: the snapshot scan, the live scan, the live entry and metadata edits, and the result. The `steamcm_refresh` request itself is not part of a golden (the case calls `buildRustRefreshInputs` and `applyRustRefreshResult` directly).
- Known-fix cases inject `isAppleSiliconMac` as true and write the fix file inside the profile; a Rust replay must supply the same two facts.

## Next

Ready for 89-05.

## Self-Check: PASSED

All created files exist; the three task commits (`50623eaba`, `afb369b48`, `494dfafe5`) are reachable from HEAD. Acceptance criteria re-run: `refresh_apply` MANIFEST present with count equal to floor (11), `enrichment` count 8 equal to floor, `write_sites` count 24 equal to floor, the tracer step's `entryAfter.is_installed` true with `steam_sync.syncedAt` set, `large-library-409` records exactly one `steam_library` and one `steam_sync` value write, every absent-entry case records `entryAfter: null` and no `steam_library` write, and the size-coercion result (`TypeError: Invalid number`) is listed above.
