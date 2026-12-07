---
phase: 89-steam-library-state
plan: 01
subsystem: testing
tags: [oracle, golden, steam, poll-events, jest, fake-home]
status: complete

requires:
  - phase: 80-steam-install-uninstall-and-update-polling-state-machines
    provides: the Rust steampoll corpus (expected-ts streams, state-events.json) and the TS state-event handler this plan records
provides:
  - "steamLibOracle/harness.ts: the harness every Phase 89 golden family records through (fake HOME, pinned Date and TZ=UTC, scripted Rust, write/compare goldens, manifest floor, retired cases)"
  - "golden/poll_events: 62 cases pinning how the TS handler applies all eight steamPollStateEvent kinds"
  - "GAMELIB_WRITE_STEAMLIB_GOLDEN write switch (TS only)"
affects: [89-04, 89-05, 89-06, 89-07, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19]

actuals:
  tokens: 90113
  tasks: 2
  commits: 2
plan_head_before: 4b033d32249f577770776b7e84a2b2a5e9806701
plan_head_after: 35cf96341ad3d2477644f4603f89cf1a48816170

tech-stack:
  added: []
  patterns:
    - "oracle goldens recorded from the real TS handler through a capturing ipc.handle; compare is the default, write is behind an env switch"
    - "cases.json is the compare-mode case list, so the corpus the cases were derived from can be deleted"
    - "each step records entry, ordered emits, reply (title, macArchCheck, bridgeAuthoritative; never applied), scripted Rust calls, parsed store files and their sha256"

key-files:
  created:
    - src/backend/testUtils/steamLibOracle/harness.ts
    - src/backend/testUtils/steamLibOracle/__tests__/harness.test.ts
    - src/backend/__tests__/oracle/steamLibPollEvents.oracle.test.ts
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/
  modified:
    - .prettierignore

key-decisions:
  - "Step shape adds fileSha256 beside files: files holds each store file parsed (so a diff reads), fileSha256 the digest of the exact bytes (so tab layout and key order are pinned)"
  - "The platform is injected as macOS on every host (isMac/isLinux/isWindows replaced per case) so install.platform and macArchCheck compare the same everywhere; one case runs as a Linux host"
  - "retiredCases returns the set of retired ids and asserts their golden files stay committed; the oracle test skips the TS run of a retired case"
  - "A dialog (promptI386Recovery) is recorded as an emit named dialog:showMessageBox and answered with the safe decline; nothing is shown"

patterns-established:
  - "Harness exports carry @public JSDoc where a later plan consumes them (knip)"
  - "Reserved golden names: MANIFEST, deltas, cases"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "Steam library oracle harness: fake-HOME profile, pinned clock and TZ, scripted Rust that rejects an unscripted channel by name, write/compare goldens, manifest floor, empty-case guard, retired cases"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/testUtils/steamLibOracle/__tests__/harness.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/poll_events: all eight event kinds, the 12 corpus state events, the 13 edge events and 37 named variants recorded from the real TS handler; compare mode is the default and a hand edit fails it"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibPollEvents.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "gamelib-steamlib fixtures are prettier-ignored"
    requirement: STM-01
    verification:
      - kind: other
        ref: "npx prettier --file-info src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/MANIFEST.json reports ignored: true"
        status: pass
    human_judgment: false
---

# Phase 89 Plan 01: Steam Library Oracle Harness and golden/poll_events Summary

**A Steam library oracle harness and 62 golden cases recorded from the real TS `steamPollStateEvent` handler, so the Rust owner can be held to the same entries, `pushGameToLibrary` order and file bytes.**

## Performance

- **Duration:** about 35 min (start time was not captured at the start of the run)
- **Completed:** 2026-11-28
- **Tasks:** 2 (a tracer and an auto task)
- **Files:** 4 source files (1 modified, 3 created) plus 64 fixture files under `golden/poll_events/`

## Accomplishments

- `harness.ts` (shared by every Phase 89 family): `withSteamLibOracleProfile` runs each case on a fresh `createFakeHomeProfile()` with `TZ=UTC`, `Date` pinned at `PINNED_NOW_MS` (2026-11-29T12:00Z), the platform injected, a real `StoreRoot` over the disk sink, a recording `sendFrontendMessage`, a scripted `requestRustInvoke` that rejects an unscripted channel by name, and a dialog that records and declines. It also exports `seedSteamLibraryState`, `snapshotSteamLibFiles`, `recordFiles`, `normalisePaths`, `writeOrCompareGolden`, `syncManifest`, `assertManifest`, `expectEmptyCasesToFail`, `recordDelta`, `retiredCases`, `GateTag`/`GATE_TAGS`, `GOLDEN_ROOT`, `PINNED_NOW_MS`.
- `harness.test.ts` (15 tests) pins: an unscripted channel rejects by name, two profiles never share a path, the clock and `Date` do not move unless the case moves them, compare mode fails on a one-character change and on a hand edit, the manifest agrees with the case list and floor, an empty case list fails, retired cases keep their golden.
- `steamLibPollEvents.oracle.test.ts` records `golden/poll_events` through `registerSteamPollEventFlows` (the `steamPollStateEvent` handle on a capturing `ipc.handle`): 62 cases, all eight kinds, every case tagged with a D-12 gate item or `none`. The idempotency probe `poll_events--installed-applied-twice` applies the same `installed` event at seq 1 and 2 and records identical entry and `fileSha256`, with a second `pushGameToLibrary`.
- `MANIFEST.json` is `{count: 62, floor: 62}`; `POLL_EVENTS_FLOOR = 62` is carried by the test itself.

## Task Commits

1. **Task 1 (tracer): harness and one `installed` event** - `ccfe8a226` (test)
2. **Task 2: all eight kinds over the corpus and the edge events** - `35cf96341` (test)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] `fileSha256` beside `files`**
- **Found during:** Task 1
- **Issue:** the plan wants both the bytes of the three store files and a `files.steam_library` value holding the `games` array. A parsed value alone loses tab layout and key order, which the Rust writer must reproduce byte for byte.
- **Fix:** each step records `files` (parsed JSON) and `fileSha256` (sha256 of the exact text). Not asserted by the plan, additive.
- **Files modified:** harness.ts, steamLibPollEvents.oracle.test.ts

**2. [Rule 3 - Blocking] Platform injection and a `settings` option**
- **Found during:** Task 1 and Task 2
- **Issue:** `installPlatformForSource` and `macArchCheckNeeded` read `isMac`/`isLinux` at call time, so a golden would differ by host; the known-fix report's `enabled` flag reads `shareDetectedFixes`.
- **Fix:** `withSteamLibOracleProfile` replaces `isMac`/`isLinux`/`isWindows` per case (macOS by default) and takes `settings`.
- **Files modified:** harness.ts

**Total deviations:** 2 auto-fixed (1 missing functionality, 1 blocking). **Impact:** additive; no plan truth changed.

## D-20 candidates

Recorded as the TS behaves; none was fixed. The Rust plan that copies each files the todo (with `severity:`, `platform:`, `ready:`).

| Case | What looks wrong | Suggested severity |
|------|------------------|--------------------|
| `macArchVerdict-32-no-library-entry`, `edge-10-macArchVerdict-32` | A `32` verdict raises the i386 recovery dialog and the known-fix report for an app with no library entry (or one that is not installed); `promptI386Recovery` is not gated on an install. | minor |
| `forcedWindowsViaBottleCleared-*` | Clears the flag in `steam_metadata` only: the library entry, `steam_library.json` and the renderer are not touched or pushed, so a stale forced-Windows state can stay visible until the next refresh. | minor |
| `edge-02-installed-4200-char-path-empty-size-null-buildid`, `edge-03-installed-non-numeric-size-64-char-buildid` | An empty or non-numeric `SizeOnDisk` is recorded as `"0 B"`, indistinguishable from a real empty install. | minor |
| `installed-native-no-entry` | Acks with `macArchCheck: true` for an app that is not in the library and changed nothing, so the shell may run a Mach-O check for it. | minor |
| `macArchVerdict-32-already-verified` | A `32` verdict overwrites an entry already marked `mac_arch_verified: true` with `64`; the handler does not re-run `macArchCheckNeeded`. | minor |

## Known Stubs

None. The dialog answer in `withSteamLibOracleProfile` is a deliberate recorded decline, not a stub.

## Threat Flags

None. The goldens carry synthetic titles, appIds and `/fake/...` paths only; `normalisePaths` rewrites the profile root to `<HOME>` and `grep` over the fixtures finds no `/Users`, `/private` or `/var/folders` (T-89-01). Write mode exists only behind `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` in the TS oracle (T-89-02). No package was installed (T-89-SC).

## Verification

- `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamLibPollEvents.oracle.test.ts src/backend/testUtils/steamLibOracle/__tests__/harness.test.ts` in compare mode: 82 passed.
- `MANIFEST.json`: `count` 62 equals `floor` 62; `npx prettier --file-info` on it reports `ignored: true`.
- `npx prettier --check`, `eslint`, `tsc --noEmit`, `knip` (no new finding), `meta/backendDiCeilings.cjs` (PASS) and `fakeHomeIsolation.test.ts` (7 passed) are clean over the written files.
- A live hand edit of one golden (`1 MiB` to `1 MiC`) failed compare mode; restoring it passed.

## Next

Ready for 89-02.

## Self-Check: PASSED

All created files exist and both task commits (`ccfe8a226`, `35cf96341`) are reachable from HEAD. Acceptance criteria re-run: MANIFEST count and floor, `pushGameToLibrary` in the tracer step's `emits`, prettier-ignored fixtures, the four harness pins, kinds equal the eight, `installed-applied-twice` byte-identical.
