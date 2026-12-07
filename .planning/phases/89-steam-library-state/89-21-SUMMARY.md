---
phase: 89-steam-library-state
plan: 21
subsystem: steam-library-state
tags: [typescript, rust, census, design-record, roadmap, todos, delete-gate, steam]
status: complete

requires:
  - phase: 89-20
    provides: the store mirrors deleted and the library mirror read-only; the last TS state owner of a ported module gone
provides:
  - "the D-25 census in steamLibPortComplete: one disposition per module of CONTEXT's 'Modules that move' (21 rows), the two census directories walked so a new file cannot appear unclassified, and the D-30 rule that each of the four poll controls has a schedule row with deletedBy 90"
  - "the SteamLibraryState field pin (D-05): library, pendingFetches, acquireMetadataSlot, releaseMetadataSlot"
  - "the Phase 89 design record in gamelib-steamlib/src/lib.rs (owner shape, four field groups and writers, persist classes and window, mirror protocol, token registers, run ledger and its Phase 90 hook, boot and reconcile bounds, the two one-way frames, the D-26 join tables)"
  - "gamelib-steampoll's record: R4 kept, R1-R3 and R5-R7 each point to what replaced them"
  - "crates README: gamelib-steamlib in the layout and a Phase 89 paragraph"
  - "ROADMAP Phase 89 SC1 names D-31 (badges pulled from the Rust-owned cache) and SC4 names D-30 (four poll controls scheduled for 90)"
  - "eleven D-20 todos for the candidates no Rust plan filed"
  - "STM-01 marked complete in REQUIREMENTS-v0.11.md"
affects: [90, 94, 97]

actuals:
  tokens: 14000
  tasks: 3
  commits: 3
plan_head_before: e89d23ff04c9c6d8d2a426ddb20b64a58a7319ea
plan_head_after: a003f80fba2b5131cc520b53a9def14f429a47fc

tech-stack:
  added: []
  patterns:
    - "a census reads another test file's table with the TypeScript parser (top-level string constants and template literals resolved) instead of importing it, so the schedule test's suites do not run twice and its SCHEDULE need not be exported"
    - "a state-owner-in-disguise detector: a module-level `new Map/Set/WeakMap/WeakSet` binding in a file declared a non-state helper fails the census, with a planted fixture so the detector is proven able to fail"

key-files:
  created:
    - .planning/todos/pending/2026-11-29-mac-arch-32-verdict-prompts-i386-recovery-for-an-app-with-no-library-entry.md
    - .planning/todos/pending/2026-11-29-mac-arch-32-verdict-overwrites-an-already-verified-64.md
    - .planning/todos/pending/2026-11-29-mac-arch-check-answers-true-for-an-app-with-no-library-entry.md
    - .planning/todos/pending/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md
    - .planning/todos/pending/2026-11-29-steam-install-event-records-an-empty-or-non-numeric-size-as-zero-bytes.md
    - .planning/todos/pending/2026-11-29-steam-uninstall-poll-tick-writes-wine-version-while-resolving-a-bottle-root.md
    - .planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md
    - .planning/todos/pending/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md
    - .planning/todos/pending/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md
    - .planning/todos/pending/2026-11-29-steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict.md
    - .planning/todos/pending/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md
  modified:
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/src/refresh.rs
    - src-tauri/crates/gamelib-steampoll/src/lib.rs
    - src-tauri/crates/gamelib-steampoll/src/win_live.rs
    - src-tauri/crates/README.md
    - .planning/ROADMAP.md
    - .planning/REQUIREMENTS-v0.11.md

key-decisions:
  - "The census has 21 rows, not 20: CONTEXT's list (15 library files, updateDetection, gameSessionState, state, two pollRust files, the registration) is 21 paths; the plan's acceptance line said 20, a miscount"
  - "A survivor row names every schedule row its file carries (`rows`), and the census fails if the schedule holds a row for that file the census does not name, so gameSessionState.ts lists all three join tables (deletedBy 90, 96, 96) and the D-30 files one row each"
  - "state.ts, updateDetection.ts, steamPollTypes.ts and the other non-state modules are `phase90-helper` with a reason; their disposition is not 'survivor' because the schedule has no row for them, and none holds a module-level collection"
  - "Three files sit beside the census in the two walked directories and are not in CONTEXT's list (installReconcile, installStop, macSteamPathFlag); they are declared ADJACENT with a reason, so a fourth cannot appear unclassified"
  - "Candidates the owner changes by design (over-bound strings D-08, the A6 boot diff, the double init push, an unrecorded non-numeric size in the reconcile) are deltas in the golden deltas.json files, not todos"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "No TS state owner of a ported module can come back: every listed module is deleted, a scheduled survivor, or a non-state Phase 90 helper, and the census fails on an unlisted file, a missing schedule row or a D-30 row whose deletedBy leaves 90"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibPortComplete.test.ts (D-25 census), run beside steamLibShimSchedule and steamPollsPortComplete"
        status: pass
      - kind: manual
        ref: "a survivor's schedule row renamed, then startInstallPolling's deletedBy moved to 96, each run once against the census and reverted: 3 failures and 1 failure"
        status: pass
    human_judgment: false
  - id: D2
    description: "The design records say what Rust owns and what Phase 90 plugs into, the README names gamelib-steamlib, and ROADMAP SC1 and SC4 name D-31 and D-30"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "RUSTDOCFLAGS='-D warnings' cargo doc -p gamelib-steamlib -p gamelib-steampoll --no-deps; cargo fmt --check; the awk counts over ROADMAP Phase 89 (1 and 1); prettier --check on the README"
        status: pass
    human_judgment: false
  - id: D3
    description: "Every D-20 candidate of 89-01, 89-04, 89-05 and 89-06 maps to a todo or a golden delta"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "pnpm planning-gates (12 of 12, todo-frontmatter-gate)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Phase 89 closes on goldens and three-OS CI: no 89-HUMAN-UAT.md, gamelib-steamlib in the rust-test.yml crate list, clippy clean for the host, x86_64-pc-windows-gnu and x86_64-unknown-linux-gnu"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "pnpm test:ci, lint, codecheck, check:ipc-contract, smoke:sidecar; cargo test -p gamelib-steamlib -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-store -p gamelib-info; cargo test --bin gamelib-shell; three cargo clippy -D warnings runs"
        status: pass
    human_judgment: false
  - id: D5
    description: "The converted Steam stack behaves correctly in a live app"
    requirement: STM-01
    verification: []
    human_judgment: true
    rationale: "D-14: no live gate in Phase 89; the first live run is the Phase 90 gate (the four deferred live checks are listed under Phase 90 handoff)"

duration: approx. 90 min (most of it the cross-target clippy builds)
completed: 2026-11-29
---

# Phase 89 Plan 21: The D-25 census, the design records and the phase gate Summary

**Phase 89 is closed: a census fails if any TS state owner of a ported module comes back, the Rust record and the crates README say what the owner holds and what Phase 90 plugs into, ROADMAP SC1 and SC4 carry D-31 and D-30, eleven missing D-20 todos are filed, and the full battery is green apart from the known failures that predate the phase.**

## Accomplishments

- **Census (Task 1, tracer).** `localLibrary.ts` as the only row first, run green, then the other 20. `CENSUS` is keyed by repo path: 2 `deleted`, 5 `survivor` (the four D-30 poll controls plus `gameSessionState.ts` with its three join tables), 14 `phase90-helper` with a reason, 21 rows. It fails when a `deleted` path exists, a `survivor` has no schedule row for that file and name, the schedule holds a row for a survivor file that the census does not name, a listed path is missing, a `phase90-helper` declares a module-level `Map`, `Set`, `WeakMap` or `WeakSet`, or a new `.ts` file appears in `steam/library/` or `steam/pollRust/` unclassified. Per D-30 each of `installPolling.ts`, `uninstallPolling.ts`, `runningPoll.ts` and `pollRust/rustSteamPoll.ts` must be a survivor whose schedule row has `deletedBy: 90`. `SteamLibraryState`'s members are pinned (D-05).
- **Counts, verified.** 21 rows (2 deleted, 5 survivor files, 14 helpers). The plan's "20" was a miscount of its own list.
- **Mutation checks, run once and reverted.** Renaming the `readRunningAppId` schedule row failed 3 census tests (the row, the D-30 rule, the survivor-file rule); moving `startInstallPolling`'s `deletedBy` from 90 to 96 failed the D-30 test. `steamLibShimSchedule.test.ts` is byte-identical to HEAD after both.
- **Design records (Task 2).** `gamelib-steamlib/src/lib.rs` now has every item the plan lists, citing D-01, D-02, D-03, D-10, D-11, D-12, D-13, D-21, D-24, D-26, D-27, D-29, D-31, and naming the Phase 90 hooks (`RunLedger::begin_run` for the TS status emitters; the field-group ops; `PersistClass::Immediate`). The stale "A later plan" lines on the resume and owner_meta groups are replaced with their real writers. `gamelib-steampoll/src/lib.rs` keeps R4 verbatim and replaces R1, R2, R3, R5, R6 and R7 with one paragraph each saying what replaced them and where; the `GAMELIB_STEAM_POLLS` text is gone. The crates README layout lists `gamelib-steamlib` and a Phase 89 paragraph states its one-way dependency on `gamelib-steampoll`.
- **ROADMAP.** Only two lines of `### Phase 89` changed: SC1 now says badges are pulled on demand from the Rust-owned cache with no badge push (D-31), SC4 says only the event-path remnants are deleted and the four poll controls stay as schedule rows deleted in 90 (D-30).
- **D-20 sweep (Task 3).** The Rust plans had filed 11 todos for the four SUMMARYs' 24 candidates. 89-21 filed 11 more (all with `severity:`, `platform:`, `ready:` in order, `pnpm planning-gates` 12 of 12). Mapping:

| Candidate (SUMMARY) | Disposition |
|---------------------|-------------|
| 89-01 `macArchVerdict-32-no-library-entry` (also 89-06 `mac_arch--verdict-32-absent-library-entry`) | todo `mac-arch-32-verdict-prompts-i386-recovery-for-an-app-with-no-library-entry` (new, `blocked`: the prompt is Phase 90 TS) |
| 89-01 `forcedWindowsViaBottleCleared-*` | todo `forced-windows-clear-leaves-the-library-entry-and-renderer-stale` (new) |
| 89-01 empty / non-numeric `SizeOnDisk` as `0 B` | todo `steam-install-event-records-an-empty-or-non-numeric-size-as-zero-bytes` (new); the reconcile and uninstall siblings are 89-09's two existing todos |
| 89-01 `installed-native-no-entry` | todo `mac-arch-check-answers-true-for-an-app-with-no-library-entry` (new) |
| 89-01 `macArchVerdict-32-already-verified` | todo `mac-arch-32-verdict-overwrites-an-already-verified-64` (new) |
| 89-04 `enrichment--install-moved-during-fetch` | existing `steam-enrichment-reverts-install-moved-during-fetch` (89-08) |
| 89-04 enrichment writes no `steam_library` bytes | existing `steam-enrichment-push-without-library-persist` (89-08) |
| 89-04 `enrichment--absent-entry` | existing `steam-enrichment-creates-an-entry-for-an-absent-app` (89-08) |
| 89-04 `poll-uninstall-size-not-numeric` | existing `steam-uninstall-observe-survivor-size-not-numeric-does-nothing` (89-09) |
| 89-04 bottle-root resolution writes `wineVersion` | todo `steam-uninstall-poll-tick-writes-wine-version-while-resolving-a-bottle-root` (new, `blocked`: `installRoot.ts` is Phase 90) |
| 89-04 `poll-uninstall-native-no-entry` | todo `steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title` (new); the survivor variant is 89-09's `steam-uninstall-survivor-without-an-entry-announces-uninstalled` |
| 89-04 `refresh_apply--entry-removed` | existing `steam-refresh-removes-an-entry-but-leaves-its-metadata` (89-08) |
| 89-05 surrogate pair at the bound, handler path does not strip | golden delta `string-over-bound-truncated` (D-08), not a todo |
| 89-05 resume clear pushes without persist | existing `steam-resume-clear-pending-push-without-persist` (89-08) |
| 89-05 `crash-mid-update-incomplete` | existing `steam-interrupted-update-resume-marker-lost-by-the-diff` (89-09) |
| 89-05 init surface and its double push | existing `steam-init-resume-surface-push-without-persist` (89-09); the double push is the delta `boot-pushes-no-cache-load` |
| 89-05 A6 (no install diff at boot) | golden delta `boot-runs-install-diff`, a named assumption, not a todo |
| 89-06 `bridge-acf-unreadable-no-candidate` | todo `steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable` (new) |
| 89-06 `registered-pics-failure-no-prior-acf-current` | todo `steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read` (new) |
| 89-06 `ts-metadata-rmw-read-before-verdict-loses-verdict` | todo `steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict` (new, `blocked`: Phase 97, D-28) |
| 89-06 `native-push-rejected-last-leaves-rust-in-flight` | todo `steam-native-in-flight-push-that-is-rejected-last-is-never-retried` (new, medium) |
| 89-10 PICS time kept beside an ACF-derived target | existing `steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target` (89-10) |

- **Gate (Task 3).** `89-HUMAN-UAT.md` does not exist; `gamelib-steamlib` is in `rust-test.yml`'s crate list (checked by `rustTestWorkflow.test.ts`, passing).

## Task Commits

1. **Task 1 (tracer): the D-25 census** - `20c2609bd`
2. **Task 2: the design records, the crates README and the ROADMAP SC1/SC4 wording** - `895f0347f`
3. **Task 3: the eleven missing D-20 todos** - `a003f80fb`

The final metadata commit (this SUMMARY, STATE.md, ROADMAP.md progress, REQUIREMENTS-v0.11.md) follows them.

## Deviations from Plan

**1. [Rule 3 - Blocking] Three pre-existing broken intra-doc links failed `cargo doc -D warnings`**
- **Found during:** Task 2 verify
- **Issue:** `gamelib-steampoll/src/lib.rs:2` linked `testing::RecordingHost` (the module is `cfg(test)` or feature gated, so rustdoc cannot resolve it), `win_live.rs:33` linked `sys` (Windows only), and `gamelib-steamlib/src/refresh.rs:11` linked `OWNER_META_KEYS` without a path. The plan's verify command could not pass without them.
- **Fix:** the first two became plain backticks; the third gained an explicit `crate::groups::OWNER_META_KEYS` target.
- **Files modified:** the three files above
- **Commit:** `895f0347f`

**2. [Plan miscount] 21 census rows, not 20**
- The plan's acceptance line says 20 paths; its own list (and CONTEXT's) is 21. The test pins 21.

**3. [Shape] The survivor row is `rows: string[]`, not `row: string`**
- `gameSessionState.ts` carries three schedule rows, so a survivor names all of the file's rows and the census fails if the schedule has one it does not name. For the four D-30 files the list is one row.

**4. [Scope, additive] ADJACENT list and an anti-vacuity floor**
- The census walks `steam/library/` and `steam/pollRust/` so "a file appears" is observable, which needed a three-file ADJACENT table (installReconcile, installStop, macSteamPathFlag, each with a reason). The schedule reader asserts at least 26 rows (the count at this plan); it is a floor and is never lowered.

**5. [Environment] The Linux clippy run needed a cross C compiler**
- `cargo clippy --target x86_64-unknown-linux-gnu` failed in `ring`'s build script on this Mac (no `x86_64-linux-gnu-gcc`). It was rerun with a scratchpad `zig cc -target x86_64-linux-gnu` wrapper as `CC_x86_64_unknown_linux_gnu` and passed; nothing in the repo changed.

## Verification

- `pnpm exec jest --runTestsByPath` over steamLibPortComplete, steamLibShimSchedule and steamPollsPortComplete: 136 tests pass; `npx prettier --check` on the census file clean.
- `pnpm planning-gates`: 12 of 12.
- `pnpm test:ci`: 26288 passed, 9 failed in the 4 known failing suites only (`iconGeometry.oracle`, `humbleFixtureRedaction`, Humble `realCapture.oracle`, `valveClient` "rejects a symlink entry"); all four are in `deferred-items.md` and none touches Phase 89.
- `pnpm lint`, `pnpm codecheck`, `pnpm check:ipc-contract`, `pnpm smoke:sidecar`: exit 0.
- `cargo test -p gamelib-steamlib -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-store -p gamelib-info`: 1292 passed, 0 failed. `cargo test --bin gamelib-shell`: 1067 passed, 0 failed, 2 ignored.
- `cargo clippy -p gamelib-steamlib -p gamelib-steampoll --all-targets -- -D warnings`: clean for the host, `x86_64-pc-windows-gnu` and `x86_64-unknown-linux-gnu`. `RUSTDOCFLAGS='-D warnings' cargo doc` and `cargo fmt --check` for the two crates: clean.
- Prettier: the census file was checked; the `.rs` files are covered by `cargo fmt` (no prettier parser); `README.md` was checked; ROADMAP.md, REQUIREMENTS-v0.11.md and the todos are under `.planning`, which prettier ignores, so no check is carried for them.

## Requirement bookkeeping

`requirements.mark-complete` looks for `.planning/REQUIREMENTS.md`, which does not exist in this milestone, and has done nothing for any Phase 89 plan. STM-01 (declared by all 21 plans) was marked complete by hand in `.planning/REQUIREMENTS-v0.11.md`: the checkbox and the traceability row (`Pending` to `Complete`).

## Phase 90 handoff

- **Schedule (deleted in 90).** The mirror and its listeners, every `steamlib*` shim, `nativeInstallsInFlight`, and the four D-30 poll controls (`installPolling`, `uninstallPolling` start/stop, `runningPoll`, `rustSteamPoll`). Deleted later: `bridgeLaunchesInFlight` and `bridgeLaunchBottles` in 96, Humble's Steam reader in 94, `steam_metadata` in 97, `macArchStore` in 92.
- **Hooks.** `RunLedger::begin_run` (route the TS `gameStatusUpdate` emitters through it), the field-group ops, `PersistClass::Immediate`.
- **Deferred live checks (first live run, the Phase 90 gate; D-14 means none ran in 89).**
  1. (89-09) An interrupted update's `steamResumePending` marker is cleared by the boot install-state diff right after the notification: todo `steam-interrupted-update-resume-marker-lost-by-the-diff` (`ready: human`); decide it before 90.2's crash and boot item.
  2. (89-17) A Mac with two per-game bridge bottles: per-bridge-root reconcile grouping and boot diff (unit-tested with scripted roots only). 89-17 also added `ReconcileInput.only` to the Rust crate, additive.
  3. (89-18) A native install start, stop and finish.
  4. (89-20, D5) Until the boot pull and the owner's READY frame fill the mirror, a read misses (the `{}` sentinel, logged once per appId) where the persisted store used to answer.

## Known Stubs

None.

## Threat Flags

None. The plan crosses no trust boundary (gates, records and docs only); T-89-37 is mitigated by the census, which no floor was lowered to satisfy.

## Self-Check: PASSED

- Files: `src/backend/__tests__/steamLibPortComplete.test.ts`, `src-tauri/crates/gamelib-steamlib/src/lib.rs`, `src-tauri/crates/gamelib-steampoll/src/lib.rs`, `src-tauri/crates/README.md` and the eleven new todos exist.
- Commits `20c2609bd`, `895f0347f` and `a003f80fb` are ancestors of HEAD.
- `.planning/phases/89-steam-library-state/89-HUMAN-UAT.md` does not exist.
