---
phase: 89-steam-library-state
plan: 06
subsystem: testing
tags: [oracle, golden, steam, update-cache, session, mac-arch, jest, fake-home]
status: complete

requires:
  - phase: 89-steam-library-state
    provides: "89-01 oracle harness (withSteamLibOracleProfile, writeOrCompareGolden, manifest floor, GateTag) and the 89-04/89-05 step shape (recordFiles with <HOME>, storeWrites)"
provides:
  - "golden/updates: 45 cases pinning every branch of detectSteamUpdates, the PICS TTL, a PICS timeout or failure, the estimate carry-over, setEstimate and invalidation (each tagged update-badge)"
  - "golden/session: 19 cases pinning the native in-flight set/delete/clear sequences and the order of the steampoll_native_in_flight pushes, the aborted flip on stop, and the bridge-failed set"
  - "golden/mac_arch: 31 cases pinning macArchCheckNeeded's truth table, applyMacArchVerdict, verifyMacArchGroundTruth, seedMacArchFromKnownFix and the steam_metadata dual-writer ordering"
affects: [89-08, 89-10, 89-11, 89-19]

actuals:
  tokens: 130660
  tasks: 3
  commits: 4
plan_head_before: eccd97f6cb1cb862de115551ca1789e2eee60ea6
plan_head_after: 68b87726a29be402ca736070484ed6a04b4758c5

tech-stack:
  added: []
  patterns:
    - "an update step records the shim observation (per candidate the kind and the ACF fields read, the PICS outcome, steamNotRunning, force, nowMs), the cache entry and the PICS time before and after, the returned states, the emits, the Rust requests and the one update-check log line"
    - "a session step runs its ops synchronously and records the flags at once and after quiescence, and the push events as sent/settled/rejected in order, with a per-push latency in event-loop turns, so the push chain's serialisation is a fact of the golden"
    - "a mac_arch step records the steam_metadata entry as text (key order) beside the file text and digest, so the dual-writer ordering is byte-visible"

key-files:
  created:
    - src/backend/__tests__/oracle/steamLibUpdates.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibSession.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibMacArch.oracle.test.ts
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/mac_arch/
  modified:
    - .planning/phases/89-steam-library-state/deferred-items.md

key-decisions:
  - "Floors are the recorded counts: UPDATES_FLOOR 45, SESSION_FLOOR 19, MAC_ARCH_FLOOR 31, each carried by its test and equal to its MANIFEST"
  - "The Steam-running read is scripted by spying listSteamClientPids (a child-process probe that reads process.platform), so the golden is host-independent and nothing is spawned"
  - "A bridge app is provisioned for real in the fake HOME (the legacy bridge bottle plus a manifest file), because the TS decides bridge-versus-registered from the disk, not from the ACF read"
  - "The session oracle supplies its own requestRustInvoke recorder (not the harness script), because the order sent/settled across a slow first reply cannot be shown by a scripted reply that resolves at once"
  - "The mac_arch dual-writer is recorded in both orders: a verdict before a TS read-modify-write keeps the verdict keys, a TS read before the verdict loses them"

patterns-established:
  - "A case that needs real time (a PICS timeout) passes timeoutMs: 20 and waits on the real timer; Date alone is pinned"
  - "A Rust-view map in a session golden applies each push when it is sent, and skips a rejected one"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "golden/updates: every detectSteamUpdates branch (registered and bridge, ACF-pending, Steam running or unknown, branch and build resolution, batching, candidate filters), the PICS TTL boundary, force, timeout and failure with and without a prior, the estimate carry-over and eviction including the real updateDone handler"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibUpdates.oracle.test.ts#steam update-cache oracle"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/session: the native in-flight push chain (a fast set then delete, two apps interleaved, clear, a repeated set, a rejected push, no Rust seam), the aborted flip through SteamGame.stop and the bridge-failed set semantics"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibSession.oracle.test.ts#steam session oracle"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/mac_arch: the six-row check truth table, the verdict with and without metadata (fabricated base, key order), the add and remove known-fix reports, the i386 prompt, verifyMacArchGroundTruth, the known-fix seed and retraction, and the verdict-versus-TS read-modify-write ordering"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamLibMacArch.oracle.test.ts#steam mac arch oracle"
        status: pass
    human_judgment: false
---

# Phase 89 Plan 06: Mac arch, update-cache and session goldens Summary

**95 goldens recorded from the real TS (45 update-cache, 19 session, 31 mac_arch): the update decision tree with its PICS TTL, the in-flight push chain with its ordering, and the Mach-O verdict with the dual-writer hazard on `steam_metadata`.**

## Performance

- **Duration:** about 50 min (the start time was not captured at the start of the run)
- **Completed:** 2026-11-29
- **Tasks:** 3 (a tracer and two auto tasks), plus one added session case
- **Files:** 3 test files created plus 98 fixture files (95 cases and 3 manifests) under three golden slices; no production code changed

## Accomplishments

- `golden/updates` (45, all tagged `update-badge`): `registered-stale-build` (the tracer), `registered-current`, the five ACF-pending arms (`update-required`, `running-steam`, `target-differs`, `scheduled-bytes`, `target-zero`) and `acf-bare-bytes-not-pending`, Steam running or unknown (`steam-running-skips-pics`, `steam-probe-unknown-skips-pics`), the bridge arms (`stale`, `current`, `beta-branch`, `branch-unresolved`), `pics-build-resolution` (gated, zero, non-numeric, numeric-valued and absent builds in one batched read), `batched-one-pics-call`, the candidate filters, the TTL (`ttl-reuse`, `ttl-boundary` at 599999 ms and 600000 ms, `ttl-reuse-registered`, `force-bypasses-ttl`, `ttl-miss-branch-changed`), timeout and failure with and without a prior for both kinds, the three registered-failure ACF comparisons (`unchanged`, `reached-target`, `moved-other`), `set-estimate`, `estimate-carried`, `estimate-dropped-on-new-target`, `invalidate`, and the real `updateDone` handler (`update-done-invalidates`, `-not-completed-invalidates`, `-keeps-other-apps`).
- `golden/session` (19): `native-set-delete` (the tracer: with a slow first reply the events read `sent 0, settled 0, sent 1, settled 1`, so Rust sees `true` then `false`), `native-two-apps-interleaved` (one global chain across two apps, final Rust view and flags agree), `native-clear` / `-clear-empty` / `-clear-after-delete`, `native-set-twice-pushes-once`, `native-delete-absent-no-push`, `aborted-flip` (stop flips `aborted`, calls the abort, keeps the entry tracked and pushes nothing), `native-push-rejected-chain-continues`, `native-push-rejected-last-leaves-rust-in-flight`, `native-no-rust-no-push`, and six bridge-failed cases.
- `golden/mac_arch` (31): the six check rows as six named cases (`check-non-native-source`, `check-not-macos`, `check-verified`, `check-macho-32`, `check-known-fix-32`, `check-none`) plus `check-bridge-source` and `check-existing-unverified`; verdict 64 and 32 with and without metadata (the fabricated base and its key order), the add report and i386 prompt, the remove report on a known-fix contradiction, the absent library entry; the five `verify-*` cases; the seed, its already-seeded no-op, retraction and two guards; and the two dual-writer cases.
- D-28 / RESEARCH Pitfall 6 is on record both ways: `verdict-then-ts-metadata-rmw` ends with the verdict keys followed by `forcedWindowsViaBottle`, and `ts-metadata-rmw-read-before-verdict-loses-verdict` ends with no verdict keys while the library entry still says `mac_arch: '64'`.

## Task Commits

1. **Task 1 (tracer): one detectSteamUpdates stale decision, recorded into golden/updates** - `ce2ab7bf0` (test)
2. **Task 2: the rest of golden/updates, and golden/session** - `7e11de13e` (test)
3. **Task 3: golden/mac_arch** - `fa67b07cc` (test)
4. **Added case: a rejected clearing push in golden/session** - `68b87726a` (test)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] Cases beyond the plan's lists**
- **Found during:** Tasks 2 and 3
- **Issue:** the plan names a floor of 10, 8 and 15. Without the extras, the ACF-pending arms, the candidate filters, the TTL boundary (599999 ms and 600000 ms), the three registered-failure comparisons, a rejected push (first and last), the no-Rust-seam session, the seed's guards and the read-before-verdict ordering were not pinned.
- **Fix:** updates 45 (plan 10), session 19 (plan 8), mac_arch 31 (plan 15). Floors are the recorded counts.
- **Commits:** `7e11de13e`, `fa67b07cc`, `68b87726a`

**2. [Rule 3 - Blocking] The platform probe and the bridge decision are not scripted by the Rust channels**
- **Found during:** Task 1
- **Issue:** `listSteamClientPids` reads `process.platform` and spawns a probe, and `findBridgeInstallBottle` reads the disk, so neither a scripted ACF reply nor the harness's platform injection reaches them.
- **Fix:** the probe is spied and answered per step (never spawns); a bridge app is provisioned in the fake HOME (legacy bridge bottle with `cxbottle.conf` plus a manifest file).
- **Files modified:** `steamLibUpdates.oracle.test.ts`
- **Commit:** `ce2ab7bf0`

**Total deviations:** 2 auto-fixed (1 missing functionality, 1 blocking). **Impact:** additive; no plan truth changed.

## D-20 candidates

Recorded as the TS behaves; none was fixed. The Rust plan that copies each files the todo (with `severity:`, `platform:`, `ready:`).

| Case | What looks wrong | Suggested severity |
|------|------------------|--------------------|
| `updates--bridge-acf-unreadable-no-candidate` | `classify` says an unreadable bridge ACF "is reported as unknown by the caller", but the caller drops the app: no result, no cache entry, and a prior entry stays as it was with its old `checkedAt`. | minor |
| `updates--registered-pics-failure-no-prior-acf-current` | A registered game with no prior knowledge and a failed PICS read is cached as `current` with no `reason`, so the badge reads "up to date" although nothing confirmed it. | minor |
| `mac_arch--ts-metadata-rmw-read-before-verdict-loses-verdict` | A TS read-modify-write that read `steam_metadata` before a verdict lands erases the verdict keys, while the library entry (and its persisted copy) keeps `mac_arch: '64'`; the next Refresh rebuilds from the metadata and the badge reverts, and `macArchCheckNeeded` asks again. This is the dual-writer hazard D-06's dot-path writes close. | medium |
| `mac_arch--verdict-32-absent-library-entry` | A `32` verdict raises the i386 recovery dialog and the add report for an app with no library entry (the same finding as 89-01's `macArchVerdict-32-no-library-entry`, now also reachable through `applyMacArchVerdict`). | minor |
| `session--native-push-rejected-last-leaves-rust-in-flight` | A rejected push is only logged and never retried: when the `false` that clears an app is the one rejected, Rust keeps the app in flight (and the install poll's native-in-flight arm) until the next push for that app, while the TS flags say it is not. | medium |

Harness note, not a TS defect: the `update check` log line says `pics=ok` for a pass that asked PICS for nothing (Steam running, ACF pending, or a TTL reuse); a Rust replay that compares logs must follow that.

## Known Stubs

None.

## Threat Flags

None. No production code changed. The fixtures carry synthetic appIds and titles and `/fake/...` paths; `normalisePaths` rewrites the profile root to `<HOME>` and a grep over the three slices finds no `/Users`, `/private` or `/var/folders` (T-89-01). The known-fix report channel is scripted (an unscripted one rejects by name) and the i386 dialog is recorded and declined, so no report or dialog leaves a test (T-89-07). Write mode exists only behind `GAMELIB_WRITE_STEAMLIB_GOLDEN=1` in the TS oracle. No package was installed (T-89-SC).

## Verification

- `GAMELIB_WRITE_STEAMLIB_GOLDEN= pnpm exec jest src/backend/__tests__/oracle`: 9 suites, 349 tests passed in compare mode; the three earlier families' goldens are byte-identical (`git status` shows no change under `poll_events`, `refresh_apply`, `enrichment`, `write_sites`, `persist`, `resume` or `reconcile`).
- MANIFEST counts equal floors: `updates` 45/45, `session` 19/19, `mac_arch` 31/31; the plan's `node -e` checks (>= 10, >= 8, >= 15) pass.
- `npx prettier --check`, `eslint` and `tsc --noEmit` over the three oracle files: clean. Fixtures are prettier-ignored (89-01). `knip` reports nothing new for the three files. `fakeHomeIsolation.test.ts`: 7 passed.
- Not run as a plan check, known unrelated failures: `iconGeometry.oracle.test.ts` (missing `MANIFEST.json`) and `humbleFixtureRedaction.test.ts` (over the untracked Humble `recorded/real/` directory), both in `deferred-items.md`.

## Notes for the next plans

- An updates replay in Rust needs, per step, the case's `world` (the registered and bridge ACF fields, the Steam pids or `unknown`, the PICS script) and `advanceMs`; `input.nowMs` is the pinned clock. `observe` is the boundary 89-19's `steamlib_update_observe` shim carries; `cacheAfter` and `picsAtAfter` are what the Rust cache must equal.
- A session replay compares `events` (the chain order, with each push's latency in `latencyTurns` of the case file's source), `flagsAtOnce` (what a tick reads before any push settled), `flagsAfter` and `rustView`. The case's own `requestRustInvoke` is not the harness's.
- A mac_arch replay needs `seed` (library and metadata), `appleSilicon`, `knownFix32` and the platform; `metadataEntryAfter` is the entry text (key order) and `metadataFileText` the file text with `<HOME>`.

## Next

Ready for 89-07.

## Self-Check: PASSED

All created files exist; the four task commits (`ce2ab7bf0`, `7e11de13e`, `fa67b07cc`, `68b87726a`) are reachable from HEAD. Acceptance criteria re-run: `updates/MANIFEST.json` present and `updates--registered-stale-build`'s cache entry reads `stale`; updates count 45 (>= 10), session 19 (>= 8), mac_arch 31 (>= 15), each equal to its floor; `session--native-set-delete` records two pushes, `inFlight: true` then `inFlight: false`; the six truth-table rows are six named cases; `mac_arch--verdict-then-ts-metadata-rmw` records the final `steam_metadata` entry with `mac_arch`, `mac_arch_source` and `mac_arch_verified` present.
