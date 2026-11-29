---
phase: 89-steam-library-state
plan: 20
subsystem: steam-library-state
tags: [typescript, sidecar, mirror, store-table, ownership-table, delete-gate, steam, humble]
status: complete

requires:
  - phase: 89-15
    provides: the SteamLibraryMirror (D-01) whose transitional set, delete and clear this plan removes
  - phase: 89-19
    provides: the last TS writer of owner state gone, and the repo-wide no-writer rule in steamLibPortComplete
provides:
  - "no steam_library or steam_sync TS store: createSteamStores builds neither, registeredStores.json has no row for them, and their storeTable.json rows stay for the Rust host through genStoreTable's EXTRA_ROWS"
  - "every former reader reads the mirror: getListOfGames and getGameInfo (library/index.ts), findGameInfo (games.ts), getSteamSyncedAt (mirror.syncedAt()), and Humble's Steam gate through an injected steamLibraryGames() reader"
  - "SteamLibraryMirror has no set, delete or clear; a @ts-expect-error pin in its test fails pnpm codecheck if a writer comes back"
  - "steamLibPortComplete forbids steamLibraryStore and steamSyncStore in src/backend"
  - "82-STATE-OWNERSHIP.md: the 2026-11-28 Phase 89 amendment, macArchStore 89 -> 92, steam_metadata 89 -> 97, the three in-memory rows, the Owner name confirmed; storeMirrorSchedule.test.ts moved with it"
  - "steamMetadataCrossProcessRead.test.ts: the cross-process read of steam_metadata proven on the real mirror-event path"
  - "the no-live-run window (A11) closed and its STATE.md Blockers/Concerns line resolved"
affects: [89-21, 90, 94, 97]

actuals:
  tokens: 15500
  tasks: 3
  commits: 4
plan_head_before: 7e24efbe3a2570e27428be2af7ff7995f5e80545
plan_head_after: 7a78c649412cc938b7d0b751d71fbcc0828b7681

tech-stack:
  added: []
  patterns:
    - "a store the Rust owner still persists but the sidecar no longer builds keeps its storeTable.json row through EXTRA_ROWS (the 86, 87 and 88.1-18 precedent), and the family, kind and storeKinds ratchets are lowered by exactly what the deletion removed"
    - "a read the TS cannot move to the mirror is proven fresh by delivering the owner's changed storeMirrorEvents through the real registerStoreWriteHandlers listener into a real mirror cell, then running the unmodified reader"
    - "a type-level writer ban: the removed members are pinned by @ts-expect-error calls wrapped in expect(...).toThrow(TypeError), so a reintroduced writer fails codecheck on the unused directive"

key-files:
  created:
    - src/backend/storeManagers/steam/__tests__/steamMetadataCrossProcessRead.test.ts
  modified:
    - src/backend/storeManagers/steam/stores.ts
    - src/backend/storeManagers/steam/mirror/SteamLibraryMirror.ts
    - src/backend/storeManagers/steam/library/index.ts
    - src/backend/storeManagers/steam/games.ts
    - src/backend/sidecar/steamAuthFlowRegistration.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/humble/library.ts
    - src/backend/humble/index.ts
    - src/backend/stores/__tests__/fixtures/registeredStores.json
    - meta/genStoreTable.ts
    - src/backend/__tests__/storeMirrorSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/storeKinds.test.ts
    - .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md
    - .planning/STATE.md

key-decisions:
  - "A10 branch taken: src/backend/humble/library.ts was tracked at HEAD, so Humble's Steam gate got an injected steamLibraryGames() reader (HumbleLibraryDeps and HumbleServicesDeps), built in bootstrap.ts from steamSession.libraryState.library.values(), and a steamLibShimSchedule survivor row (member, deletedBy 94)"
  - "The A11 hazard 89-19 handed on was settled by proof, not by a move: steamMetadataStore is a MirrorCell and the shell tells the cell about the owner's writes (Origin::Rust) as storeMirrorEvent op:'changed', so the TS read is fresh; mac_arch_verified is not on the library entry, so there was nothing on the mirror to move the read to"
  - "genStoreTable keeps the two rows with tsNames unchanged, so storeTable.json is byte-identical (generator --check passes); the seed harness writes the two files through stores built for the seed alone, because the oracle harness test asserts the conf layout of the bytes"

patterns-established:
  - "a deleted TS store has to be removed from four bookkeeping lists at once: registeredStores.json, EXPECTED_KINDS plus MIN_CONSTRUCTIONS (storeKinds), the NO_TS_STORE lists of the cache and user-state family suites, and the EXPECTED_KINDS floor in storeTable.test.ts"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "No non-test backend code names steamLibraryStore or steamSyncStore; getListOfGames, getGameInfo, findGameInfo, getSteamSyncedAt and Humble's gate read the library mirror; the two rows stay in storeTable.json"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__ (games.test getGameInfo block, library.test), src/backend/sidecar/__tests__/steamFlows.test.ts, src/backend/humble/__tests__/library.test.ts"
        status: pass
      - kind: unit
        ref: "src/backend/stores/__tests__/storeTable.test.ts and the cache and user-state family suites"
        status: pass
    human_judgment: false
  - id: D2
    description: "SteamLibraryMirror has no writer besides applyFrame, applySnapshot and applyReply, proven by the compiler; steamLibPortComplete forbids the two store names in src/backend"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/SteamLibraryMirror.test.ts and src/backend/__tests__/steamLibPortComplete.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "A write the Rust owner makes to steam_metadata is what the TS seedMacArchFromKnownFix reads next (the 89-19 hazard)"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/steamMetadataCrossProcessRead.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "82-STATE-OWNERSHIP.md and storeMirrorSchedule.test.ts agree on every Phase 89 change, and the A11 line is out of STATE.md"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/storeMirrorSchedule.test.ts and createStores.test.ts"
        status: pass
    human_judgment: false
  - id: D5
    description: "The sidecar behaves correctly in a live app with the stores gone (first library paint, Steam sync stamp, Humble ownership gate)"
    requirement: STM-01
    verification: []
    human_judgment: true
    rationale: "D-14: no live gate in Phase 89; the first live run is the Phase 90 gate. Until the boot pull and the owner's READY frame fill the mirror, a read misses where the persisted store used to answer; the unit tests pin that the miss is the {} sentinel logged once, and the order of the pull and the first read is not observable without a live app"

duration: approx. 25 min
completed: 2026-11-29
---

# Phase 89 Plan 20: The store mirrors deleted and the library mirror read-only Summary

**The sidecar no longer builds `steam_library` or `steam_sync`: every reader reads the D-01 library mirror, the mirror has no TS writer (the compiler says so), the Phase 89 ownership changes are one amendment matched by the schedule test, and the no-live-run window opened in 89-13 is closed.**

## Accomplishments

- **Readers moved (Task 1, tracer).** `getListOfGames` returns `[...mirror.values()]`; `getGameInfo` and `findGameInfo` drop the store fallback (a miss is still the `{}` sentinel logged once per appId); `getSteamSyncedAt` returns `mirror.syncedAt() ?? null`. The two `CacheStore` constructions, their `registeredStores.json` rows and the `steamLibraryStore` and `steamSyncStore` members are gone.
- **Store table kept.** `steam_library` and `steam_sync` move into `genStoreTable.ts` `EXTRA_ROWS` with their `tsNames`, so `storeTable.json` is byte-identical (`genStoreTable.ts --check` passes) and the Rust host still opens both files. No data migration; files keep their names and bytes (T-89-36).
- **A10 (recorded).** `src/backend/humble/library.ts` existed at HEAD, so the "branch that adds the reader" ran: `HumbleLibraryDeps.steamLibraryGames` (and the same member on `HumbleServicesDeps`), built in `bootstrap.ts` from `steamSession.libraryState.library.values()`, a `steamLibShimSchedule` survivor row (`member`, `deletedBy: 94`), and `Pick<Stores, 'humble'>` on the library's deps. The `steam-session-state` boot step runs before `humble-services`, so the session is there.
- **Mirror read-only (Task 2).** `set`, `delete` and `clear` removed from `SteamLibraryMirror`. Its test pins each with a `// @ts-expect-error` call inside `expect(...).toThrow(TypeError)`. `steamLibPortComplete` gets two `SCOPED_FORBIDDEN` rows (`steamLibraryStore`, `steamSyncStore`) scoped to `src/backend` outside tests, with a case that the renderer store path is outside.
- **A11 hazard (89-19's handoff).** `seedMacArchFromKnownFix` reads `mac_arch_verified` from `steamMetadataStore`, and `verifyMacArchGroundTruth` does not read the store at all (its gate is the owner's `check` op). `mac_arch_verified` is not on `SteamGameInfo`, so there was nothing on the mirror to read instead. The store is a `MirrorCell` that the shell updates with `changed` events for a write by a Rust module (`mirror_event_for`), and the owner opens its metadata store on the shell's one `StoreHost` (`store_boot::host()`). `steamMetadataCrossProcessRead.test.ts` proves the read is fresh on that path: events validated against the channel's schema, delivered through the real `registerStoreWriteHandlers` listener into a real root's cell, then the unmodified seed run over the real store (sub-key writes, a whole entry that was absent, a stale event and a cleared mark).
- **Ownership record (Task 3).** One `### 2026-11-28 (Phase 89 planning and execution, D-24, D-26, D-27, D-28)` amendment with a table of every changed cell (old, new, reason), the three new in-memory rows (`steam-library-mirror`, `steam-join-tables`, `steam-oneway-listeners`, no `*`), `gamelib-steamlib Owner` on the three 89 rows, the `steam-install-runtime` note, the A10 reader and the Sequencing rule check. `storeMirrorSchedule.test.ts` moved in the same commit.

## Task Commits

1. **Task 1 (tracer): store mirrors deleted, readers moved** - `d541f7aa3`. The tracer's own `<verify>` (codecheck, the Steam, store, Humble and sidecar suites, the grep over non-test backend code, prettier) passed before expansion; the grep found no remaining name.
2. **Task 2: the mirror becomes read-only** - `88061414d`.
3. **A11 hazard proof** - `a526a049a`.
4. **Task 3: the amendment, the schedule and the closed window** - `7a78c6494`.

## No-live-run window (A11) closed

The window opened in **89-13**, when the Rust owner and the not yet converted TS writers both held Steam library state and some TS readers still read the TS store cell. It narrowed in **89-19**, which removed the last TS writer of owner state (enforced repo-wide by `steamLibPortComplete`). It closes in **89-20**, which moves the last TS store readers (`getListOfGames`, `getGameInfo`, `findGameInfo`, `getSteamSyncedAt` and Humble's gate) to the mirror, deletes the two stores, removes the mirror's own transitional writers, and proves the one remaining TS read of a Rust-written file (`steam_metadata`) fresh. From here the sidecar reads Steam library state only as Rust's answer. The STATE.md Blockers/Concerns line 89-13 added was resolved with `state.resolve-blocker` (the awk gate over that section counts 0). The window closing is a statement about code, not a live check: D-14 still holds, so the first live run of the converted stack is the Phase 90 gate.

## Verification

- `pnpm codecheck` clean; `pnpm lint` 0 errors, `production: PASS | tests: PASS`; `pnpm find-deadcode` PASS (308 baselined).
- `pnpm exec jest src/backend meta`: 682 suites passed, 4 failed, 4 skipped (9 tests failed, 18427 passed). All four failures are the ones in `deferred-items.md`: `humbleFixtureRedaction`, Humble `realCapture.oracle`, `valveClient` "rejects a symlink entry", `iconGeometry.oracle`. `nativeSeamPortComplete` did not flake.
- `node meta/runTs.cjs --bundle --platform=node --target=node22 meta/genStoreTable.ts --check`: `storeTable.json` is up to date.
- Prettier clean on every touched non-ignored path and on `steam/__tests__/` (`.planning` is prettier-ignored, so the amendment is hand-matched to the surrounding table).
- Acceptance greps: no non-test backend line names either store (the plan's `git grep` exits 1); the two `storeTable.json` rows are present; `SteamLibraryMirror` has no `set`, `delete` or `clear`; the `@ts-expect-error` pin is in its test; `storeMirrorSchedule.test.ts` holds `macArchStore: 92`, `steam_metadata: 97` and `DELETED_IN_PHASE_89`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `DELETED_IN_PHASE_89` landed in Task 1, not Task 3**
- **Found during:** Task 1
- **Issue:** deleting the two registrations turned `storeMirrorSchedule.test.ts` red ("due after 85 still exists") the moment Task 1 committed; the plan puts `DELETED_IN_PHASE_89` in Task 3. Task 3's pairing rule (doc and test together) concerns the `macArchStore` and `steam_metadata` cells, which are in the doc's column; the set does not touch the doc.
- **Fix:** added the set, its use in the violations check and its `it` block in Task 1's commit so every commit is green; the header paragraph and the two moved cells followed in Task 3 with the doc, in one commit.
- **Commit:** d541f7aa3, 7a78c6494

**2. [Rule 3 - Blocking] The bookkeeping lists a deleted TS store must leave**
- **Found during:** Task 1
- **Issue:** `storeKinds.test.ts` (`EXPECTED_KINDS`, `MIN_CONSTRUCTIONS` 43 -> 41, the D-02 library-store list), `storeTable.test.ts` (its floor 43 -> 41), `cacheFamily.test.ts` and `userStateFamily.test.ts` (the `NO_TS_STORE` lists) each name the stores, and none was in the plan's file list.
- **Fix:** each updated by exactly what the deletion removed, with the ratchet comments in the house style (a floor is lowered by the deleted construction, never to turn a run green); `storeKinds` also pins that both names have no TS construction and stay table rows of the right kind.
- **Commit:** d541f7aa3

**3. [Rule 3 - Blocking] The oracle harness and about twenty suites still named the deleted stores**
- **Found during:** Task 1
- **Issue:** `seedSteamLibraryState` wrote the stores and used the mirror's `library.set`; `flowHarness`, `testHumble`, `steamFlows.test.ts`, `games.test.ts` and a dozen jest store mocks named `steamLibraryStore` or `steamSyncStore`.
- **Fix:** the harness seeds the mirror through `steamLibraryTestHandle` and writes the two seed files through stores built for the seed alone (its test asserts the conf layout of the bytes); the Humble harnesses inject `steamLibraryGames`; `steamFlows.test.ts` hands the boot a seeded session; the `getGameInfo` store-fallback tests in `games.test.ts` became mirror tests (a hit, a miss, the miss logged once, `isGameAvailable` on a hydrated mirror); the dead mocks were removed. Stale comments in `gameSessionState.ts`, `gameUninstall.ts`, `installRoot.ts` and `downloadmanager/utils.ts` were corrected.
- **Commit:** d541f7aa3

**4. [Rule 1 - Bug] An 89-19 test broke `tauriShellSource`'s helper-scope test**
- **Found during:** Task 2 (full `src/backend/__tests__` run)
- **Issue:** `steamLibPortComplete.test.ts` (89-19) names the literal `'src-tauri/src/main.rs'` in a fixture, which `tauriShellSource.test.ts` "no test or meta script reads main.rs directly" flags as an offender. It was red at HEAD before this plan.
- **Fix:** the fixture names `src-tauri/src/steamlib_dispatch.rs`, which proves the same thing (a Rust path is outside the write scope).
- **Commit:** 88061414d

**5. [Rule 2 - Missing critical] The A11 hazard test**
- **Found during:** Task 2 (89-19's handoff, which this plan owns)
- **Issue:** the plan's tasks do not name the hazard, and no moved reader covers it: the data is not on the mirror.
- **Fix:** `steamMetadataCrossProcessRead.test.ts` (see Accomplishments), as its own commit.
- **Commit:** a526a049a

**Total deviations:** 5 auto-fixed (1 bug, 1 missing critical, 3 blocking). **Impact:** no plan truth changed; the plan's `files_modified` grew by the ratchet tests, the family suites, the harnesses and the humble and sidecar tests.

## Authentication Gates

None.

## Issues Encountered

- `pnpm lint` takes over three minutes and was run in the background; no error. The full jest run over `src/backend` and `meta` takes about five minutes.
- `createTestManagerDeps` does not forward `storeRoot`, so the oracle harness spreads it onto the deps after the call (the seed needs the harness's own root).

## Known Stubs

None.

## Threat Flags

None. T-89-35 (a TS writer reintroduced after the cutover) is mitigated by the mirror's type (no writer, pinned by `@ts-expect-error`) and by `steamLibPortComplete` forbidding both store names in `src/backend`. T-89-36 (a rollback build cannot read the library) is mitigated: no migration, byte-compatible files, `storeTable.json` unchanged. T-89-SC: no package installed.

## Self-Check: PASSED

- Created and modified files exist: `steamMetadataCrossProcessRead.test.ts`, `89-20-SUMMARY.md`, the amended `82-STATE-OWNERSHIP.md` (FOUND).
- Commits `d541f7aa3`, `88061414d`, `a526a049a`, `7a78c6494` are ancestors of HEAD (FOUND); `commits: 4` measured from the ledger (`7e24efbe3..HEAD`).
- Every acceptance criterion of the three tasks re-run and passing; the plan-level verification re-run (above).
