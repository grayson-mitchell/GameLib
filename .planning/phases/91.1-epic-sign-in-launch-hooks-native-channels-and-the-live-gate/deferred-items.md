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

- The two shell-bin reds the dispatch note named (`steamlaunch_dispatch_delete_route_...` and `steamsvc_dispatch::...a_download_that_dies_mid_body...`)
  were left alone, as told.
