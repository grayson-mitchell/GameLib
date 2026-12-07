---
phase: 89-steam-library-state
plan: 05
subsystem: testing
tags: [oracle, golden, steam, persist, resume, reconcile, jest, fake-home]
status: complete

requires:
  - phase: 89-steam-library-state
    provides: "89-01 oracle harness (withSteamLibOracleProfile, writeOrCompareGolden, manifest floor) and 89-04 storeWrites and the home-normalised file digest"
provides:
  - "golden/persist: 9 cases pinning the exact bytes of store_cache/steam_library.json and steam_sync.json as the TS writes them"
  - "golden/resume: 14 cases pinning every install-start breadcrumb writer and the init() resume surface with its self-heal"
  - "golden/reconcile: 21 cases pinning refreshInstallState, restoreLocalSteamLibrary, the art-URL rewrite and the boot-versus-focus split"
affects: [89-06, 89-07, 89-08, 89-09, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19]

actuals:
  tokens: 108000
  tasks: 3
  commits: 3
plan_head_before: ee9ab33a2ee598d9dca82615c842839425e3a059
plan_head_after: 01b3743662758737e9240cd558eceebb6bf72352

tech-stack:
  added: []
  patterns:
    - "a persist step records the files as text (fileText, profile root as <HOME>) read in the same turn the op returned in, beside the parsed files and the sha256, so 'persisted inside the call' is a fact of the golden"
    - "a reconcile case is data: a world (the ACFs the native, bottle and bridge roots hold, the live Rust polls, the downloading scan) and a list of steps (init, refreshInstallState, restoreLocalSteamLibrary), each with its own world"
    - "a seed path written {native}/Game, {bottle}/Game or {bridge}/Game is that root's common folder, resolved when the case runs, so a seed can match what a scan reports without a machine path in the case list"

key-files:
  created:
    - src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibResume.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibReconcile.oracle.test.ts
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/persist/
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/resume/
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/
  modified: []

key-decisions:
  - "Floors are the recorded counts: PERSIST_FLOOR 9, RESUME_FLOOR 14, RECONCILE_FLOOR 21, each carried by its test and equal to its MANIFEST"
  - "The entry schema's 4096 bound is recorded as zod 4 measures it (code points, not UTF-16 units), so the string cases are two ASCII cases and two surrogate-pair cases instead of the plan's two"
  - "The reconcile roots use the default bottle names rather than getSteamBottleSettings(), so the wineVersion write the settings getter makes lands inside the reconciling step, as it does at a real focus"
  - "init() and the focus reconcile are recorded as separate steps of one case (init-sequence, crash-mid-*), so 89-09 can file the A6 boot-time difference against a named case"

patterns-established:
  - "Step shape stays input, entryAfter (or libraryAfter), emits, reply, rust, storeWrites, files, fileSha256; persist and resume add fileText"
  - "A bridge or bottle reconcile case carries -d15 in its id (D-15: pinned by goldens only)"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "golden/persist: the bytes of steam_library.json and steam_sync.json recorded from the TS (breadcrumb key order, envelope and timestamp text, the Refresh strip, the string bound, syncedAt, the install-event path that does not strip)"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts#steam persist oracle"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/resume: markSteamNativeInstallStarted (persist inside the call), clearSteamResumeBreadcrumb, markSteamInstallIncomplete, the resume clear that pushes without persisting, and the init() surface with the breadcrumb self-heal"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibResume.oracle.test.ts#steam resume breadcrumb oracle"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/reconcile: refreshInstallState (flips, stale version and path, bridge-authoritative, bottle and bridge sources, crash cases, idempotency), restoreLocalSteamLibrary, migrateStaleArtUrls and the init() sequence beside the first focus"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibReconcile.oracle.test.ts#steam reconcile oracle"
        status: pass
    human_judgment: false
---

# Phase 89 Plan 05: Persist, resume and reconcile goldens Summary

**44 goldens recorded from the real TS (9 persist, 14 resume, 21 reconcile): the byte layout the Rust owner must write, the breadcrumb writers and boot surface it must reproduce, and the boot and focus reconcile split that 89-09's shared READY reconcile will differ from.**

## Performance

- **Duration:** about 25 min (the start time was not captured at the start of the run)
- **Completed:** 2026-11-29
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 3 test files created plus 47 fixture files under three golden slices; no production code changed

## Accomplishments

- `golden/persist` (9): `breadcrumb-key-order` (the tracer: the four `steamResume*` keys in the order the TS writes them, on disk when `markSteamNativeInstallStarted` returns), `envelope-and-timestamp` (a fresh store's first write: tab indent, `games`, `__internal__.gamelib.schemaVersion`, `__timestamp.games` as `Sun Nov 29 2026 12:00:00 GMT+0000 (Coordinated Universal Time)`), `strip-drops-invalid-optional` (a Refresh drops an invalid enum and a wrong-typed optional), `string-at-bound` / `string-over-bound` / `string-surrogate-pair-at-bound` / `string-surrogate-pair-over-bound`, `steam-sync-synced-at`, and `handler-path-does-not-strip` (an install event persists an over-bound path as it came). Every step stores the files as exact text (`fileText`), beside the parsed files and the digest.
- `golden/resume` (14): `mark-started-on-installed` / `-on-not-installed` / `-absent`, `clear` / `clear-absent` / `clear-no-breadcrumb`, `mark-incomplete` / `-absent`, `interrupted-clear-pushes-without-persist` and `interrupted-not-pending-pushes-nothing`, and four `init-surface` cases: two breadcrumbs with one self-healed by the scripted `steampoll_breadcrumb_installed_on_disk` reply, an ACF-scanned download with no breadcrumb, an app a live in-process install owns (skipped), and a failed scan (the breadcrumb still surfaces).
- `golden/reconcile` (21): `flipped-to-installed` (with the arch-check backstop call), `-live-poll` (no call), `-linux-host`, `flipped-to-uninstalled`, `version-stale`, `path-stale`, `bridge-authoritative-d15-native-copy-ignored` / `-bridge-copy-wins`, `bottle-source-d15`, `native-wins-over-bottle-d15`, `bridge-source-d15`, `crash-mid-install-incomplete`, `crash-mid-update-incomplete`, `idempotent-second-run`, `restore-local-library` / `-push-all`, `art-url-rewrite` / `-idempotent` / `-already-migrated`, `init-sequence`, `scan-unavailable-skips-reconcile`. Crash, init and flip cases are tagged `crash-boot-reconcile`; the version case `update-badge`; bridge cases `mac-steam-managed`.
- A6 is visible in the goldens: `init-sequence` step 1 (init) makes no `steamfiles_scan_acfs` call and leaves a stale installed entry installed; step 2 (the focus) flips it. The same split shows in `crash-mid-install-incomplete` and `crash-mid-update-incomplete`.

## Task Commits

1. **Task 1 (tracer): markSteamNativeInstallStarted's bytes on disk, recorded into golden/persist** - `3b9dcf6ac` (test)
2. **Task 2: the rest of golden/persist, and golden/resume** - `56fb78205` (test)
3. **Task 3: golden/reconcile** - `01b374366` (test)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan's premise] The string bound counts code points, not UTF-16 units**
- **Found during:** Task 2
- **Issue:** the plan records "4096 and 4097 UTF-16 units, counting a surrogate pair as two". The entry schema's `str()` is `z.string().max(4096)` on zod 4, which measures code points: a string of 4097 UTF-16 units with one surrogate pair is 4096 code points and is KEPT, and the first draft of the case (a 4097-unit string ending in a pair) failed its own "dropped" assertion.
- **Fix:** four cases instead of two: ASCII 4096 (kept) and 4097 (dropped), and a surrogate-pair string of 4096 code points / 4097 units (kept) and 4097 code points / 4098 units (dropped). A Rust port must count `chars().count()`, not `encode_utf16().count()`.
- **Files modified:** `steamLibPersist.oracle.test.ts`
- **Commit:** `56fb78205`

**2. [Rule 2 - Missing critical functionality] Cases beyond the plan's list**
- **Found during:** Tasks 2 and 3
- **Issue:** the plan names a floor of 6, 8 and 12. Without the extras, the string bound's two measures, the no-op and absent paths of each breadcrumb writer, the live-poll and Linux arms of the flip, the native-over-bottle precedence, the update-crash interplay, the push-all restore and the scan-unavailable skip were not pinned.
- **Fix:** persist 9 (plan 6), resume 14 (plan 8), reconcile 21 (plan 12). Floors are the recorded counts.
- **Commits:** `56fb78205`, `01b374366`

**Total deviations:** 2 auto-fixed (1 bug in the plan's premise, 1 missing functionality). **Impact:** additive; the plan's truths hold, with the bound recorded as the TS measures it.

## D-20 candidates

Recorded as the TS behaves; none was fixed. The Rust plan that copies each files the todo (with `severity:`, `platform:`, `ready:`).

| Case | What looks wrong | Suggested severity |
|------|------------------|--------------------|
| `persist--string-surrogate-pair-at-bound` | The schema bound is in code points while the plan and the file are in UTF-16 units: a 4097-unit path is kept and a 4098-unit path is dropped. Not a TS bug, but the Rust owner can silently differ on an emoji-bearing path unless it counts `chars()`. | minor |
| `persist--handler-path-does-not-strip` | An install event persists an over-bound `install_path` unstripped; only a Refresh strips, so a persisted entry can be one the Refresh would have stripped, until the next Refresh. | minor |
| `resume--interrupted-clear-pushes-without-persist` | The resume clear pushes `steamResumePending: false` and writes no `steam_library` bytes: the store still holds `true`, so a restart before another write re-surfaces the resume. | medium |
| `reconcile--crash-mid-update-incomplete` | Boot marks an installed entry resumable (`steamResumePending: true`, still installed), then the first focus finds no fully installed manifest and replaces the install with `{}`: the resumable marker (and any breadcrumb fields) go with it, so the resume offer disappears until the next boot's scan. | medium |
| `resume--init-surface*`, `reconcile--init-sequence` | The cache load pushes every entry, and a surfaced app is pushed a second time with `steamResumePending: true`: two `pushGameToLibrary` for one app in one boot. | minor |
| `reconcile--init-sequence` | A6: init() runs no install-state reconcile, so a stale `is_installed: true` entry stays installed (and Play stays enabled) from boot until the first window focus. | medium |

Harness note, not a TS defect: the toast body under jest is the translation key (`gamelib:steam.resumeAvailable.notify`), because i18next is not initialised; a Rust replay compares the toast's title and count, not its body.

## Known Stubs

None.

## Threat Flags

None. No production code changed. The fixtures carry synthetic appIds and titles and `/fake/...` paths; `normalisePaths` and the digest rewrite map the profile root to `<HOME>`, and a grep over the three slices finds no `/Users`, `/private` or `/var/folders` (T-89-06). The only fixed paths outside `<HOME>` are `/fake/...` and `/usr/share/steam`, the built-in library path `getSteamLibraries` always returns. Write mode exists only behind `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` in the TS oracle. No package was installed (T-89-SC).

## Verification

- `GAMELIB_WRITE_STEAMLIB_GOLDEN= pnpm exec jest src/backend/__tests__/oracle src/backend/testUtils/steamLibOracle`: 7 suites, 230 tests passed (the three new suites, the existing four, byte-identical goldens: `git status` shows no change under `poll_events`, `refresh_apply`, `enrichment` or `write_sites`).
- MANIFEST counts equal floors: `persist` 9/9, `resume` 14/14, `reconcile` 21/21; the plan's `node -e` checks (>= 6, >= 8, >= 12) pass.
- `npx prettier --check`, `eslint` and `tsc --noEmit` over the three oracle files: clean. Fixtures are prettier-ignored (89-01).
- Not run: `iconGeometry.oracle.test.ts` (known unrelated failure, `MANIFEST.json` missing, in `deferred-items.md`).

## Notes for the next plans

- A persist, resume or reconcile replay in Rust needs `seed` (the library, metadata and `syncedAt`, with `<HOME>` paths), each step's `input` (for reconcile, the world: the three roots' ACFs, the live polls, the downloading scan) and the scripted Rust replies, which are in each step's `rust`.
- `persist` and `resume` steps carry `fileText`: the exact bytes of the three store files read in the same turn the op returned in. 89-08 compares those byte for byte; `fileSha256` is the same bytes with the profile root as `<HOME>`.
- The bottle and bridge roots in a reconcile golden are under `<HOME>/Library/Application Support/CrossOver/Bottles/...`; a bridge case writes an empty `appmanifest_<id>.acf` in the legacy bridge bottle because bridge attribution reads the manifest from disk.
- A native flip on macOS calls `steampoll_mac_arch_verdict` (scripted to `null`, inconclusive) unless a Rust install poll is live; the call is in the step's `rust`.

## Next

Ready for 89-06.

## Self-Check: PASSED

All created files exist; the three task commits (`3b9dcf6ac`, `56fb78205`, `01b374366`) are reachable from HEAD. Acceptance criteria re-run: `persist/MANIFEST.json` present; the breadcrumb golden lists `steamResumePending`, `steamResumeTargetSteamappsDir`, `steamResumeInstalldir`, `steamResumeInstalledAtStart` in that order; persist count 9, resume 14, reconcile 21, each equal to its floor; `resume--interrupted-clear-pushes-without-persist` records one `pushGameToLibrary` and no `steam_library` store write; `reconcile--idempotent-second-run`'s second step records no emits and no store writes with an unchanged digest; `reconcile--init-sequence`'s init step records no `steamfiles_scan_acfs` call.
