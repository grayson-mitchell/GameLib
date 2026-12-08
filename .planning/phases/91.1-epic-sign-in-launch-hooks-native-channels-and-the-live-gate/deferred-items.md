# Deferred items, phase 91.1

Nothing outstanding. The entries 91.1-05, 91.1-09 and 91.1-12 recorded (the two `loginWindowRig.ts` knip findings, the
`golden_library_runner` manifest count and the five oracle-rig Jest reds) were closed by 91.1-13.

## 91.1-16 (found 2026-12-09, not caused by it)

- `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  (`src/steamlaunch_dispatch.rs:2318`, `gamelibDelete` is false where the test expects true) and
  `steamsvc_dispatch::tests::a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes`
  (`src/steamsvc_dispatch.rs:2260`, "the 4 bytes never reached the .part") fail deterministically in
  `cargo test --bin gamelib-shell` (1223 of 1226 passed before the third, ours, was fixed). Neither module nor any
  steam crate is touched by 91.1-16 (`git diff --stat cc20c0fda..HEAD` over `src-tauri/src/steam*` and
  `crates/gamelib-steam*` is empty). A clean-HEAD run was attempted in a `git worktree` of `cc20c0fda` and stopped at
  `gamelib-shell`'s build script (a fresh worktree needs the sidecar-sea and vite build prep), so the evidence is
  the unchanged code, not a clean-HEAD red. Owner: whoever next touches 90.2 steamlaunch / steamsvc.
- CLOSED by 91.1-17 (`biased;` in `init_and_sweep_bounded`, 10 of 10 solo runs; 2 of 6 failed before the fix).
  `gamelib-legendary` `tests/watcher.rs::the_bounded_boot_init_runs_to_its_end_and_gives_way_to_the_exit` (91.1-15)
  failed 4 of 6 runs when run alone (`an exit that began ends the boot init`, `watcher.rs:268`) and passed in the
  full-crate runs. Cause: the first call over a
  quiet profile finishes, then `init_and_sweep_bounded` is called with an already-cancelled token, and the
  `tokio::select!` is unbiased, so a ready `init_and_sweep` can win. Fix: `biased;` with the token arm first in
  `library::init_and_sweep_bounded`. Not done here (91.1-15's file, outside this plan's scope).

## 91.1-17 (found 2026-12-09, not caused by it)

- `pnpm exec tsc --noEmit -p .` fails with one error: `src/frontend/helpers/index.ts(55,5): TS2322: Type 'string | undefined' is not
  assignable to type '"--skip-upload" | "--skip-download" | "--force-download" | "--force-upload" | null | undefined'`. The renderer's
  `syncSaves` helper types its `arg` as `string`, and `window.api.syncSaves` now takes the closed sync-direction list. It arrived with
  `2275c00e7` (91.1-16, "the syncSaves arg accepts only the sync directions"): that commit changed the zod enum and did not change the
  helper or its two callers (`Settings/sections/SyncSaves/legendary.tsx`, `Game/GamePage/actions/cloudSync.ts`). 91.1-17 touches no
  renderer file. Fix: type the helper's `arg` (and the callers' `syncType`) as the same union. Owner: 91.1-23 (the native channels
  and the renderer's side of them) or a quick task; `pnpm codecheck` stays red until then.
- The two shell-bin reds the dispatch note named (`steamlaunch_dispatch_delete_route_...` and `steamsvc_dispatch::...a_download_that_dies_mid_body...`)
  were left alone, as told.
- `meta/__tests__/loginWindowSeamPredicateRemoved.test.ts` (REQ-39-03) fails on one line: `src/backend/storeManagers/legendary/__tests__/oracle/user.oracle.test.ts:240`
  (`options.seam ?? {}` reads as the same-line optional-chaining form of the removed `getLoginWindowSeam()` predicate). The file came with
  `a1efa1b86` (91.1-12's oracle) and 91.1-17 does not touch it. Fix: reword the line (a local named `seamOptions`) or add the file to that gate's
  documented exceptions. It was the only red of a whole-repo `pnpm exec jest` (1135 of 1136 suites passed, 25041 tests).
