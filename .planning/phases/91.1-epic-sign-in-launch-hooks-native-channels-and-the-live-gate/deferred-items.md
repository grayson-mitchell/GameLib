# Deferred items, phase 91.1

## Found by 91.1-05 (out of scope, not fixed)

- `pnpm find-deadcode` reports two new knip findings, both in `src/backend/testUtils/legendaryOracle/loginWindowRig.ts`
  (added by 91.1-04): type `SeamAnswer` and type `SeamRejects` are exported and unused. Remove the exports or tag a
  justified one `@public`. 91.1-05's own files have no finding.

## Found by 91.1-09 (out of scope, not fixed)

- `src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs` fails two tests
  (`the_floors_equal_the_manifest_and_the_cases_on_disk`, `every_golden_library_runner_case_replays`):
  `golden/library_runner/MANIFEST.json` counts 35 since 91.1-06 (`35287dcb0`, the uncached `getLaunchOptions` golden), and the
  replay still expects 34 and does not replay that case. Pre-existing; 91.1-09 touches neither the slice nor the file.

## Found by 91.1-12 (out of scope, not fixed)

All pre-existing at the 91.1-12 start (the same runs fail with 91.1-12's changes absent) and all caused by files under
`src/backend/testUtils/legendaryOracle/` added by 91.1-04 to 91.1-06. 91.1-12 touches none of them.

- `src/backend/__tests__/legendaryFixtureRedaction.test.ts`: 22 `golden/user/*` and `golden/logout/*` fixtures trip the token
  and display-name rules (the `user--login--*` and `user--is-logged-in--*` cases carry `account_id`/`displayName`/token fields).
- `src/backend/__tests__/humbleShortcutsShimSchedule.test.ts`: `createLoginWindowSeamSlot`'s importer list now holds
  `testUtils/legendaryOracle/loginWindowRig.ts`, which the row does not list.
- `src/backend/__tests__/engineWineShimSchedule.test.ts` (and the `engineWinePortComplete` and `launchPortComplete` suites,
  which import its schedule): the `runnerCall` row does not list `testUtils/legendaryOracle/launchRig.ts` as a caller.
- `pnpm find-deadcode`: still the two `loginWindowRig.ts` findings recorded under 91.1-05; 91.1-12 adds none.
