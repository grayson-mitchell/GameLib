## Deferred Items

- `steamLibPortComplete.test.ts` fails 2 tests at the 90.2-16 base (`41f05c2c8`), before any 90.2-16 change
  status: resolved (`0de3364b2`, 2026-12-05)
  **What:** "D-30: each of the three surviving poll controls ..." expects a poll-control row `deletedBy: 90.2` and
  receives `101`; "every schedule row in a census survivor file is named by its census row" finds an unlisted
  `isDelegatedInstallPolling`. Both follow from 90.2-14's ruling-7 re-schedule (the router's repair and moveInstall reach
  Phase 101), which the steamLib census in that test was not updated for.
  **Found by:** 90.2-16's broad sweep; reproduced in a detached worktree at `41f05c2c8`. Not touched by 90.2-16
  (scope boundary).
  **Resolved:** `0de3364b2` (`fix(90.2-14)`). The schedule was right and the census test was stale: `moveNative.ts`
  imports `readRunningAppId` (101) and `gamedetails/dispatch.ts` imports `isDelegatedInstallPolling` (98). The census
  now lists both `installPolling.ts` rows, and `D30_POLL_CONTROLS` is keyed by row, pinning four controls in three
  files (90.2, 98, 101, 95). It also checks that every row in a poll-control file is pinned. 62/62 pass, and 871/871
  across the census, the four schedule suites, launchPortComplete and engineWinePortComplete.

- `gamelib-steamlaunch` `tests/gate_tags.rs` fails 1 test at HEAD `70cd22d37` (found by 90.2-20, not caused by it)
  status: resolved (`d33867aaf`, attributed to 90.2-18)
  **What:** `every_recorded_case_carries_a_vocabulary_tag_and_an_id_under_its_family` panics: golden
  `update_route/update--acf-read-rejects` has an id that is not prefixed `update_route--`. The golden was added by
  90.2-18's `bb329f78f` (the update route recorded from the TS); the gate test is 90.2-05's `02cf1a1ec`. 90.2-20
  touches neither the fixtures nor the gate.
  **Found by:** 90.2-20's Task 1 verify (`cargo test -p gamelib-steamlaunch`); the other crate suites pass.
  **Fix (not applied, scope boundary):** rename the case id (and any sibling `update--` ids in that family) to the
  `update_route--` prefix, or record the family under the id prefix the recorder writes.
  **Resolution:** the second option. All 19 `update_route` ids use `update--` and no other family does, so
  `case_prefix` in `gate_tags.rs` registers `update--` as update_route's short prefix, beside 90.2-05's `watch--`
  (launch_watch) and `dl--` (direct_launch). The other families' checks are unchanged, and the foreign-id guard
  now also proves that an `update--` id outside update_route fails. The goldens and the recorder are untouched.
  `cargo test -p gamelib-steamlaunch` passes in full (gate_tags 7/7, golden_update_route 1/1).
- `cargo fmt --check` fails at HEAD on the generated `src-tauri/src/ipc_contract.rs` (found by 90.2-20)
  status: open
  **What:** HEAD `70cd22d37`'s generated contract has 237 rustfmt diffs (checked by `rustfmt --check` on
  `git show HEAD:src-tauri/src/ipc_contract.rs`); every hand-written file is fmt-clean. `pnpm gen:ipc-contract` does not
  run rustfmt over its output, so every plan that regenerates the contract inherits the failure.
- `pnpm backend-di-ceilings` fails on the router's two test files (found by 90.2-25)
  status: resolved
  **What:** `router/__tests__/memberReads.test.ts` (3 `jest.mock`) and `router/__tests__/steamRouter.test.ts` (16) were
  created by 90.2-24 with no ceiling entry, and the ratchet refuses a new entry ("remove it instead"). The gate was
  already red at 90.2-24's HEAD on these two and on two shrinks (`protocol.test.ts` 6 -> 5, `installFlows.test.ts`
  12 -> 7); 90.2-25 lowered the two shrinks with its own ceiling edits. `pnpm backend-di-ceilings` is in `.husky/pre-push`.
  **Fix (not applied, scope boundary):** convert the router tests' module mocks to `jest.spyOn` over the real modules
  (the 90.2-25 `bridgeInstallForm.test.ts` pattern for the logger), or rule that router tests take a baseline entry.
  **Resolution (`26518d7b8`, attributed to 90.2-24):** the first option, with no ceiling entry and no production change.
  Both files carry 0 `jest.mock` (3 -> 0, 16 -> 0): each function the router branches into is `jest.spyOn` on its own
  module, the host is `jest.replaceProperty` on `backend/constants/environment`, and `isSteamGameAvailable` reads a real
  temp install directory instead of a `graceful-fs` mock. Test counts are unchanged (memberReads 20, steamRouter 34).
  `pnpm backend-di-ceilings` passes (`jestMock=1206 (312 files)`).
