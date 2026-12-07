---
phase: 89-steam-library-state
plan: 08
subsystem: steam-library-state
tags: [rust, owner, field-groups, refresh, enrichment, resume, golden, steam]
status: complete

requires:
  - phase: 89-04
    provides: golden/refresh_apply, golden/enrichment and golden/write_sites, recorded from the TS
  - phase: 89-05
    provides: golden/resume and golden/persist
  - phase: 89-07
    provides: the gamelib-steamlib owner, the install group and D-12 persistence
provides:
  - "Owner::apply_refresh: a Refresh as an owner_meta merge, so a slow Refresh cannot overwrite install, resume or mac_arch state (79-REVIEW WR-01/WR-04)"
  - "Owner::apply_enrichment: owner_meta keys only, never fabricating an entry, never reverting install state"
  - "ResumeOp and Owner::resume (MarkStarted Immediate, Clear and MarkIncomplete coalesced, ClearPending Skip), Owner::breadcrumb_app_ids, Owner::bridge_installed"
  - "OWNER_META_KEYS, MAC_ARCH_KEY, RESUME_GROUP_KEYS and the per-group property tests in tests/field_groups.rs"
affects: [89-09, 89-10, 89-11, 89-12, 89-13, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19, 89-21]

actuals:
  tokens: 23000
  tasks: 3
  commits: 3
plan_head_before: f522cb390843cf3edf270839df6d90b740906695
plan_head_after: 2e98503fde8b0c204f89bd45dc87ce83326e6024

tech-stack:
  added: []
  patterns:
    - "an op that may find nothing to do reports it through edit_existing_when: no rev, no push, no write"
    - "a delta case is checked against a reference built from independent data (the seed, the live entry), and its bytes must differ from the TS"
    - "the per-group property tests use a deterministic xorshift generator over entries holding keys of all four groups"

key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/src/refresh.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_refresh_apply.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_resume.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
    - src-tauri/crates/gamelib-steamlib/tests/field_groups.rs
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/refresh_apply/deltas.json
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/enrichment/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamlib/src/groups.rs
    - src-tauri/crates/gamelib-steamlib/src/owner.rs
    - src-tauri/crates/gamelib-steamlib/src/lib.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_persist.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs

key-decisions:
  - "A Refresh merges: an entry the owner holds takes its owner_meta keys from the result and every other key from itself, in the result's key order; a new appId is inserted whole and returned in needs_reconcile; an absent one is removed; entry order is the result's"
  - "The Refresh's strip covers the owner_meta keys of a held entry only: stripping its install keys would be a write of the install group, and they were never the Refresh's"
  - "Enrichment merges by insert_js and is PersistClass::Skip (the copied D-20 quirk), so it never fabricates an entry and never reverts install state"
  - "Write counts are compared as: bytes moved means the TS value-write count (its __timestamp frames are the same write), bytes did not move means none, because the store skips a write that leaves the bytes as they are"
  - "bridge_installed takes the PersistClass as its other install ops do (the plan wrote (app_id, install_path))"

patterns-established:
  - "A resume op is one enum variant carrying its persist class, so 'which ops reach the disk' is read in one place"
  - "The golden replays of earlier plans' stand-in feeds (refreshApply, markNativeInstallStarted in golden/persist) are replaced by the real ops"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "apply_refresh merges only owner_meta into an existing entry, so an install that landed during a Refresh is kept (WR-01); a new entry is inserted whole and reported for reconcile, an absent one is removed, one Refresh is one steam_library write and one steam_sync write"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_refresh_apply (11 refresh_apply cases, the 409-entry case counts one write of each file)"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test field_groups#refresh_and_enrichment_touch_only_owner_meta_on_existing_entries"
        status: pass
    human_judgment: false
  - id: D2
    description: "apply_enrichment merges owner_meta keys, never fabricates, never reverts install state, persists nothing (copied quirk)"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_refresh_apply#golden_enrichment_replays_every_recorded_case (8 cases, 2 named deltas)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The resume group's four writers are Owner::resume ops; MarkStarted is on disk before it returns and survives a drop with no flush"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_resume (10 op cases, the kill test, breadcrumb_app_ids)"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_poll_events#golden_poll_events_install_incomplete_cases_replay_through_the_resume_group (5 cases)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The bridge install mark and the force uninstall are install-group ops; the six write_sites cases replay"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test golden_write_sites"
        status: pass
    human_judgment: false
  - id: D5
    description: "D-10 per group: an install, resume, or refresh/enrichment op changes no key of another group (the one named exception: install: {} drops the resume keys)"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test field_groups (install_ops_touch_only_install_keys, resume_ops_touch_only_resume_keys, refresh_and_enrichment_touch_only_owner_meta_on_existing_entries)"
        status: pass
    human_judgment: false

duration: 20 min
completed: 2026-11-29
---

# Phase 89 Plan 08: Resume and owner_meta field groups Summary

**The owner now has all three of its writable field groups. A Refresh is a merge of owner_meta keys into the entry the owner holds, so a slow Refresh can no longer overwrite install, resume or mac_arch state it snapshotted earlier. The four resume writers are `Owner::resume` ops, and the Refresh, enrichment, resume and install-group goldens replay against the real ops.**

## Performance

- **Duration:** about 20 min (start 00:11 to 00:31 by the machine clock)
- **Tasks:** 3 (a tracer and two auto tasks)
- **Files:** 7 created and 5 modified under `gamelib-steamlib`, plus 5 todos

## Accomplishments

- **`refresh.rs`.** `Owner::apply_refresh(RefreshInput { entries, synced_at_ms }) -> RefreshReply { rev, upserts, removed, needs_reconcile }` runs under one lock and one `rev`. Entries follow the result's order. A held entry becomes the result's owner_meta keys plus its own other keys (the result's key order first, a key only the entry has after them). A new appId goes in whole and is listed in `needs_reconcile`; a held appId absent from the result is listed in `removed` and dropped. Every stored entry is truncated (D-08) and stripped, in that order. One `pushGameToLibrary` per entry goes out after the lock is released, then one coalesced `steam_library` write and one `steam_sync` write. `Owner::apply_enrichment(app_id, game)` merges the game's owner_meta keys with `insert_js`, pushes, and is `PersistClass::Skip`.
- **`groups.rs`.** `OWNER_META_KEYS` (26 keys), `is_owner_meta_key`, `MAC_ARCH_KEY`, `RESUME_GROUP_KEYS`, `ResumeOp`, `Owner::resume`, `Owner::breadcrumb_app_ids` and `Owner::bridge_installed`. `MarkStarted` writes the four keys in the TS order and is `Immediate`; `Clear` drops the three breadcrumb keys and sets `steamResumePending: false`, a no-op when the entry carries none of the four; `MarkIncomplete` writes `is_installed: false` and `steamResumePending: true`; `ClearPending` is `Skip` and a no-op unless the entry is pending.
- **`owner.rs`.** `edit_existing_when`: an op reports whether it changed the entry, and an unchanged one moves no rev, pushes nothing and persists nothing (the TS guards that return before re-persisting the library). `edit_existing` is now a wrapper over it.
- **Goldens.** `golden refresh_apply: compared 11 floor 11`, `golden enrichment: compared 8 floor 8`, `golden resume: compared 10` (the 4 `init` boot-surface cases are the reconcile plan's), `golden write_sites(install): compared 6`, `golden poll_events(resume): compared 5`, and the `golden/persist` replay (9 of 9) now drives the real `apply_refresh` and `resume(MarkStarted)` instead of the stand-in feeds 89-07 used. The 409-entry case counts exactly one write of each file through a recording `StoreHost::with_writer`.
- **Property tests.** `tests/field_groups.rs`: `install_ops_touch_only_install_keys` (400 rounds, now including `bridge_installed`), `resume_ops_touch_only_resume_keys` (600 rounds), `refresh_and_enrichment_touch_only_owner_meta_on_existing_entries` (300 rounds, with a `mac_arch` key in the generated entries). A mutation that let the merge copy `mac_arch` from the result, and one that treated `install` as owner_meta, each turned the test red.
- **Kill test (Pitfall 5, T-89-12).** After `resume(MarkStarted)`, with no `await`, the owner is dropped without a flush and `steam_library.json` already holds `steamResumePending: true` and both breadcrumb values.
- **OWNER_META_KEYS against the assembler.** Re-derived from `gamelib-steamcm/src/refresh/assemble.rs` and `GameInfoCore`/`SteamGameInfo`: every key `assemble_library` writes is in the list except the three it shares with other groups (`is_installed` and `install`, and `mac_arch`, which is a top-level entry key the assembler writes as `unknown` by default). The RESEARCH table lists the same keys; the only difference is spelling (`extra.*` and `is_*_native` there, `extra` and the three `is_*_native` keys here, because `extra` is owned whole).

## Task Commits

1. **Task 1 (tracer): `apply_refresh` keeps the install that landed during the Refresh** - `70749b0a7` (feat). Tracer gate: `<verify>` re-run, green; a mutation that made `install` and `is_installed` owner_meta turned the replay red at the library assertion, and was reverted.
2. **Task 2: every refresh_apply and enrichment golden, the property tests, the todos** - `cd2a2f218` (feat)
3. **Task 3: the resume group, bridge install mark, resume and write-site goldens, installIncomplete poll cases** - `2e98503fd` (feat)

**Plan metadata:** the docs commit that follows this file.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Premise] Three golden cases are named deltas, not replays**
- **Found during:** Task 2
- **Issue:** the plan says `golden/refresh_apply`, `golden/enrichment` replay with identical entries, emits and bytes. Three recorded cases are the TS behaviour D-10 exists to remove: `refresh_apply--install-unchanged-keeps-rust-fields` (the TS took Rust's `2 MiB` install object when nothing had moved; the owner keeps the object the poll wrote, `1 MiB`), `enrichment--absent-entry` (the TS creates an entry from the caller's copy; the owner never fabricates) and `enrichment--install-moved-during-fetch` (the TS reverts the install that landed during the fetch; the owner keeps it).
- **Fix:** `golden/refresh_apply/deltas.json` and `golden/enrichment/deltas.json` name them, each with its reason. A delta's expectation is built from independent data (the library the owner held, the live entry) and its bytes must differ from the TS's, so a delta cannot hide a real difference. Every other case replays exactly.
- **Commit:** `cd2a2f218`

**2. [Rule 1 - Bug in the plan's premise] The Refresh strip would have written the install group**
- **Found during:** Task 2 (`field_groups.rs`)
- **Issue:** stripping the merged entry whole dropped an invalid optional key inside a held entry's `install` object, which is a write of the install group by a Refresh.
- **Fix:** for a held entry the strip applies to the owner_meta keys only (`strip_owner_meta`); the other keys stay as they are, in place. A new entry is stripped whole, as the TS did. Nothing observable differs, because the install values the TS stripped came from Rust's assembler and were valid, and the poll-written ones are valid too.
- **Files modified:** `refresh.rs`
- **Commit:** `cd2a2f218`

**3. [Rule 3 - Blocking] The write-count comparison**
- **Found during:** Task 2
- **Issue:** the TS records four store frames for a Refresh (`games`, `__timestamp.games`, `syncedAt`, `__timestamp.syncedAt`), and the owner makes one file write for each of the two files. The store also skips a write that would leave the bytes as they are (the same Refresh applied twice), where the TS wrote again.
- **Fix:** the replay counts value writes only (the `__timestamp.<key>` frame is the same logical write), and expects none for a file whose bytes did not move. The 409-entry case therefore pins one `steam_library` write and one `steam_sync` write.
- **Commit:** `cd2a2f218`

**4. [Rule 3 - Ordering] The resume property test landed in Task 3**
- **Found during:** Task 2
- **Issue:** Task 2's action lists `resume_ops_touch_only_resume_keys`, but `Owner::resume` is Task 3's.
- **Fix:** Task 2's commit holds the install and the refresh/enrichment tests; Task 3's adds the resume test and a `bridge_installed` arm to the install test. All three named tests exist at the end of the plan.
- **Commit:** `2e98503fd`

**5. [Rule 2 - Missing coverage] The stand-in feeds of golden/persist became the real ops**
- **Found during:** Tasks 2 and 3
- **Issue:** 89-07 replayed `refreshApply` and `markNativeInstallStarted` through `replace_entries` and told this plan to replace them.
- **Fix:** `golden_persist.rs` drives `apply_refresh` and `resume(MarkStarted)`; the same 9 goldens pass with the same named delta.
- **Commits:** `cd2a2f218`, `2e98503fd`

**6. [Minor signature] `bridge_installed` takes the persist class**
- **Issue:** the plan writes `bridge_installed(app_id, install_path)`; every other install op takes a `PersistClass`.
- **Fix:** `bridge_installed(app_id, install_path, class)`. The dispatcher plan chooses the class (the TS persists on the set, so `Coalesced`).
- **Commit:** `2e98503fd`

**7. [Rule 2 - Missing coverage] Four owner_meta todos rather than one**
- **Issue:** the plan names the enrichment-no-persist todo and "every other owner_meta D-20 candidate from 89-04".
- **Fix:** filed `steam-enrichment-push-without-library-persist` (minor, `ready: code`, copied), `steam-enrichment-reverts-install-moved-during-fetch` (medium, `blocked`), `steam-enrichment-creates-an-entry-for-an-absent-app` (minor, `blocked`) and `steam-refresh-removes-an-entry-but-leaves-its-metadata` (minor, `blocked`). The two `blocked` enrichment ones are bugs the owner does not copy but `enrichOnce` keeps until Phase 90 ports it onto `apply_enrichment`.
- **Commit:** `cd2a2f218`

**Total deviations:** 7 (3 premise or bug, 2 missing coverage, 2 blocking or ordering). **Impact:** no plan truth changed; the three deltas are the plan's D-10 consequences made explicit.

## D-20 filed

| Candidate | File | Copied by Rust |
|-----------|------|----------------|
| enrichment pushes, persists nothing | `2026-11-28-steam-enrichment-push-without-library-persist.md` | yes (`Skip`) |
| ClearPending pushes, persists nothing | `2026-11-28-steam-resume-clear-pending-push-without-persist.md` | yes (`Skip`) |
| Refresh drops an entry, its `steam_metadata` stays | `2026-11-29-steam-refresh-removes-an-entry-but-leaves-its-metadata.md` | yes (metadata is the TS's until 90) |
| enrichment reverts an install moved during the fetch | `2026-11-29-steam-enrichment-reverts-install-moved-during-fetch.md` | no (delta) |
| enrichment creates an entry for an absent app | `2026-11-29-steam-enrichment-creates-an-entry-for-an-absent-app.md` | no (delta) |

The other 89-05 candidates for the resume group (`resume--init-surface*` double push, `reconcile--crash-mid-update-incomplete`, `reconcile--init-sequence`) are the boot surface and reconcile, which 89-09 ports and files (its plan names `steam-init-resume-surface-push-without-persist`).

## Issues Encountered

None open. `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` are the known unrelated failures in `deferred-items.md`; neither was run or touched.

## Known Stubs

None. `RefreshReply::needs_reconcile` and `removed` are real outputs; the reconcile pass that consumes `needs_reconcile` and the shell/TS code that consumes `removed` are 89-09 and Phase 90.

## Threat Flags

None. The crate adds no endpoint, auth path or file access of its own. Register: T-89-11 (`apply_refresh` and `apply_enrichment` write only `OWNER_META_KEYS` on a held entry; the three property tests and the tracer replay are the check; mutation-tested), T-89-12 (`MarkStarted` is `Immediate`; the kill test proves the key is on disk with no flush), T-89-SC (no package installed, `Cargo.lock` untouched).

## Verification

- `cargo test -p gamelib-steamlib`: 8 unit, `field_groups` 4, `golden_persist` 1 (`compared 9 floor 9`), `golden_poll_events` 4 (`install: compared 31`, `resume: compared 5`), `golden_refresh_apply` 3 (`refresh_apply: compared 11 floor 11`, `enrichment: compared 8 floor 8`), `golden_resume` 5 (`compared 10`), `golden_write_sites` 1 (`write_sites(install): compared 6`), `persist_window` 10. All green.
- `cargo clippy -p gamelib-steamlib --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamlib --check`: clean.
- `pnpm planning-gates`: 12 of 12 passed (the five todos carry `severity:`, `platform:`, `ready:` on consecutive lines, in that order).
- Prettier: the `.rs` files are covered by `cargo fmt`; the two `deltas.json` are fixtures and the todos are under `.planning`, both prettier-ignored, so no `prettier --check` is carried.

## Notes for the next plans

- 89-09 consumes `RefreshReply::needs_reconcile`; its reconcile ops go through the same `edit_existing_when`.
- Phase 90's Refresh shim calls `apply_refresh` with the result's `games` and `Date.now()` and uses `removed` to drop the `steam_metadata` entry and push the removal.
- `Owner::resume` and `apply_enrichment` are what the dispatcher (89-12) exposes as `steamlib_resume` and `steamlib_apply_enrichment`; `bridge_installed` is `steamlib_bridge_installed`.
- `golden/resume`'s four `init` cases are not replayed here: they scan ACFs and notify, which is 89-09's boot surface.

## Next

Ready for 89-09.

## Self-Check: PASSED

All created files exist (the crate's `refresh.rs`, the four test files, both `deltas.json` and the five todos); `70749b0a7`, `cd2a2f218` and `2e98503fd` are reachable from HEAD; `refresh.rs` holds `pub fn apply_refresh` and `needs_reconcile`; the three replay lines of Task 3 and the two of Task 2 print with N at or above 1 and equal to the floor where one is printed; the two named todos exist with the three triage keys in order.
