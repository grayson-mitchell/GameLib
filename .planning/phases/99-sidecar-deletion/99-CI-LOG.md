# Phase 99: CI log

One `## Round N` section per CI round. Round 1 comes from plan 99-01; later rounds come from 99-26 and 99-18.

## Round 1

**The push gate FAILS on this commit: `pnpm lint` exits 1 (one error), so the `.husky/pre-push` hook would refuse a push of it.**

Commit: 9b501f1c060df58f797be9166a69d290b9a59db9

Run on 2026-12-23 on macOS (arm64), in the plan's own worktree after `pnpm install --frozen-lockfile`, `pnpm build:sidecar-sea`
and `pnpm exec vite build`. Node 22.23.4, pnpm 10.28.0, cargo 1.99.1. Task 1 pushed, tagged and dispatched nothing.

The local remote-tracking `origin/main` is `26050b1473`; this commit is 1217 commits ahead of it and 0 behind (not fetched in
this task). The plan measured 958 at `200bbb0706`.

### Pre-push checks

| Check                               | Exit | Note                                                          |
| ----------------------------------- | ---- | ------------------------------------------------------------- |
| `pnpm codecheck`                    | 0    |                                                               |
| `pnpm lint`                         | 1    | 1 error, 232 warnings; production scope passes, tests fails   |
| `pnpm prettier`                     | 0    |                                                               |
| `pnpm i18n --fail-on-update`        | 0    | run alone; left no change in the tree                         |
| `pnpm find-deadcode`                | 0    |                                                               |
| `pnpm boundaries`                   | 0    |                                                               |
| `pnpm steam-line-ceiling`           | 0    |                                                               |
| `pnpm backend-di-ceilings`          | 0    |                                                               |
| `pnpm gameinfo-narrowing-ceiling`   | 0    |                                                               |

The one lint error: `src/frontend/state/__tests__/SteamRequestNotice.test.ts:259:9`,
`@typescript-eslint/no-unnecessary-type-assertion`. It is item 6 of
`2026-12-23-six-red-checks-on-main-found-by-the-98-3-validation.md`. No phase 99 plan names that file, so as planned nothing
fixes it. `lint.yml` is expected to be red on this commit for the same reason (inferred, not yet run).

### Rust workspace tests

`cargo test --workspace --no-fail-fast -j 10` from `src-tauri/`, private cargo target: exit 0. 599 test result lines,
11538 passed, 0 failed, 11 ignored.

| Crate | Target | Test name | Tracked by |
| ----- | ------ | --------- | ---------- |

No failed Rust tests on this Mac.

Reds listed in pending todos that did **not** reproduce in this run (macOS only; Linux and Windows are not measured):

| Todo                                                                  | What passed here                                                                 |
| --------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| `2026-12-23-six-red-checks-on-main-found-by-the-98-3-validation.md`   | Rust items 2 to 5                                                                |
| `2026-12-19-steam-delete-route-rust-test-fails.md`                    | `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`    |
| `2026-12-20-rust-ci-test-failures-outside-phase-92-2.md`              | the named macOS tests, and the named Linux and Windows tests as run on macOS     |
| `2026-12-19-depot-long-outage-fetch-test-flakes-under-load.md`        | `a_long_outage_after_fetching_began_demotes_no_host` (flaky; one pass)           |
| `2026-12-17-steambridge-redist-no-crossover-reap-test-intermittent.md` | `redist::tests::no_crossover_install_skips_the_kill_but_still_reaps` (flaky)   |

### One jest case checked beside the plan

The plan expected `test.yml` to be red for `src/backend/__tests__/shellLogCategoryOnly.test.ts`. That suite passes on this
commit (45 of 45); `25f3f946aa` changed the failing log line. No other jest suite was run.

### Not run in this round

The CI-only steps that are not among the nine checks (for example the clippy ratchet, the rest of jest, `smoke:sidecar`,
`cargo deny`) were not run locally.

### Operator answers

The six questions of Task 2 (its item 3 asks for nothing) and one more, whether to fix the lint error and then push local
`main` up to the tested commit plus that fix, were asked in one message on 2026-12-23. The whole reply, verbatim: "yes, fix and push".

| #   | Question                                               | Answer                                                             |
| --- | ------------------------------------------------------ | ------------------------------------------------------------------ |
| 1   | Push `main` now, and who pushes                        | yes: the orchestrator, once (the lint question, answered "yes")    |
| 2   | Later pushes for 99-26 and 99-18 authorised in advance | not answered, so each push is asked for                            |
| 3   | Releases, tags and dispatches                          | not answered (nothing to decide; each is asked at its own step)    |
| 4   | A Linux desktop that can run an AppImage               | yes (2026-12-24) |
| 5   | The Windows 11 machine, and owned EA/Ubisoft/GOG v1    | Windows machine: yes. Owned EA/Ubisoft/GOG v1 titles: "not sure about games" (2026-12-24) |
| 6   | Signed-in store accounts on each OS                    | no store account is missing on any machine (2026-12-24) |
| 7   | Add the library-empty bug to the macOS sitting         | yes (2026-12-24) |

### CI

**The list of Rust reds is not complete. On Windows and Linux the multi-crate `cargo test` step never ran, so this round
measures nothing about the 43 crates in it, including `gamelib-steambridge` on Windows (99-24).**

Commit pushed and tested: `7856dbca72d32f6f37475ad2533d05f1d1639bae`, which is START (`9b501f1c06`) plus one commit that
removes the lint error. The orchestrator committed it directly on START and pushed exactly that commit with the hook active, a
plain fast-forward `26050b1473..7856dbca72`. Task 3 pushed nothing.

| Workflow           | Job / OS                    | Run id      | Conclusion |
| ------------------ | --------------------------- | ----------- | ---------- |
| Rust test          | cargo-test (macos-latest)   | 51280648831 | failure    |
| Rust test          | cargo-test (ubuntu-latest)  | 51280648831 | failure    |
| Rust test          | cargo-test (windows-latest) | 51280648831 | failure    |
| Test               | ci                          | 51280648664 | success    |
| Lint               | lint                        | 51280648712 | success    |
| Code check         | codecheck                   | 51280648669 | success    |
| Supply-chain audit | pnpm-audit                  | 51280648661 | failure    |
| Supply-chain audit | cargo-deny                  | 51280648661 | failure    |

Dependabot's own update runs on the same commit also had two failures (51280597012, 51280597219); they are not in the tables.
`Test` is green, so the jest red the plan expected for 99-02 did not occur.

#### Which Rust steps ran, per OS

| Step of `rust-test.yml`                           | macOS                    | Ubuntu                       | Windows                            |
| ------------------------------------------------- | ------------------------ | ---------------------------- | ---------------------------------- |
| 11: `-p gamelib-safety -p gamelib-testutil`       | passed                   | passed                       | **failed** (stopped at first red)  |
| 12: `-p gamelib-proc`                             | passed                   | **failed** (stopped, at lib) | never ran                          |
| 13: the 43 other crates, `--no-fail-fast`         | ran all, 2 targets red   | **never ran**                | **never ran**                      |
| 14: static codec linkage (`gamelib-depot-cli`)    | never ran                | never ran                    | never ran                          |
| 16: `cargo check --all-targets`                   | Linux only               | passed                       | Linux only                         |
| 17: `--bin gamelib-shell`                         | passed (2152)            | failed (2123 pass, 1 fail)   | failed (2061 pass, 12 fail)        |
| 19: clippy ratchet                                | passed                   | not on Linux                 | failed                             |

Never ran, in detail:

- Windows: `gamelib-safety` test target `trust_root_contract` and its doc tests, all of `gamelib-testutil`, all of
  `gamelib-proc`, all of step 13, step 14.
- Ubuntu: the `gamelib-proc` integration targets `exit_run`, `orphans`, `runner`, `spec_runner`, its `standin` binary tests and
  doc tests, all of step 13, step 14.
- macOS: step 14.

Steps 12, 13 and 14 run only if the steps before them passed. So 99-26 sees no Windows or Linux result for step 13 until steps
11 and 12 are green on that OS.

#### Why macOS is red in CI and was green locally

Same tests: CI counts 11536 passed and 2 failed, the local run 11538 passed. Both CI failures are timing-dependent tests that
pending todos already describe. The hosted runner being slower than this Mac is the likely reason (inferred, not measured).

#### Red tests and steps

| OS      | Crate and target                                  | Test or step                                                                                  | First line of the failure                                                   | Owner                                                               |
| ------- | ------------------------------------------------- | --------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| macOS   | `gamelib-steambridge` `golden_launch_flow`        | `a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails`    | `engine_ledger_mark_stopped: recorded, but the Rust never made it`          | 99-14 (todo `2026-12-13-golden-launch-flow-deadline-fires-...`)     |
| macOS   | `gamelib-steambridge` `helper_probe_loopback`     | `a_response_split_across_writes_is_reassembled`                                               | `the truncated frame waited for the rest`                                   | 99-14 (todo `2026-12-20-rust-ci-test-failures-...`)                 |
| Ubuntu  | `gamelib-proc` lib                                | `kill_tree::unix::tests::end_game_tree_with_an_escaper_counts_it_and_reads_killed`            | `the count the diagnostic line states` (left 0, right 1)                    | 99-14 (new: no todo, file not in 99-14's list)                      |
| Ubuntu  | `gamelib-proc` lib                                | `kill_tree::unix::tests::kill_game_tree_follows_a_descendant_out_of_the_group_and_spares_a_bystander` | `the premise: the grandchild sits outside the leader's group`       | 99-14 (new: no todo, file not in 99-14's list)                      |
| Ubuntu  | `gamelib-shell`                                   | `steambridge_dispatch::session_tests::steambridge_bottled_script_raiser_answers_stdout_and_fixed_words` | `the argv is -e then the script, stdout trimmed`                  | 99-14                                                               |
| Windows | `gamelib-safety` `golden_protected_roots`         | `every_recorded_case_replays`                                                                 | `setting-equals-user-folder.json` (two root lists differ)                   | 99-14 (new: no todo, not named in 99-14)                            |
| Windows | `gamelib-shell`                                   | `app_shell_native::tests::app_management_status_is_granted_at_the_exact_probe_path`           | left and right differ by `\` against `/` before the probe file name         | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `settings_native::tests::a_boot_on_a_fresh_profile_writes_both_documents_and_says_so`         | `assertion left == right failed` (two settings documents differ)            | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `steam_refresh_facts::tests::steam_refresh_facts_roots_reproduce_every_recorded_case`         | `golden roots: Error("invalid escape", line: 1, column: 45)`                | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `steambridge_dispatch::session_tests::steambridge_bottled_script_raiser_answers_stdout_and_fixed_words` | `Err("osascript-not-started")` where an `Ok` was expected         | 99-14                                                               |
| Windows | `gamelib-shell`                                   | `steambridge_dispatch::tests::boot_builds_the_helper_context_over_a_path_that_does_not_exist_and_spawns_nothing` | `assertion left == right failed` (helper path is `None`) | 99-14                                                               |
| Windows | `gamelib-shell`                                   | `uninstall_native::tests::uninstall_native_a_per_game_bottle_removal_replaces_the_prefix_removal` | `index out of bounds: the len is 0 but the index is 0`                  | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `uninstall_native::tests::uninstall_native_an_unreadable_census_is_sent_as_null_and_nothing_is_removed` | `canonicalize-failed` where `known-installs-unreadable` was expected | 99-14 (new)                                                       |
| Windows | `gamelib-shell`                                   | `uninstall_native::tests::uninstall_native_another_install_inside_the_prefix_refuses_and_removes_nothing` | `Null` where `"GOG One"` was expected                        | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `uninstall_native::tests::uninstall_native_shortcut_inputs_read_the_stored_library_and_settings_files` | the same path joined with `\` against `/`                      | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `uninstall_native::tests::uninstall_native_gog_census_is_at_slot_two_and_a_refusal_removes_nothing` | `index out of bounds: the len is 0 but the index is 0`               | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `uninstall_native::tests::uninstall_native_the_prefix_requests_carry_the_census_and_the_self_key` | `assertion left == right failed` (1 against 2)                           | 99-14 (new)                                                         |
| Windows | `gamelib-shell`                                   | `wine_facts::tests::a_sideload_title_runs_from_its_executables_folder_or_not_at_all`          | `Some("/games/quail/game.exe")`: left `None`                                | 99-14 (new)                                                         |
| Windows | workspace, all targets                            | step 19, clippy ratchet: `dead_code` 34 (ceiling 5)                                           | `FAIL: 29 new warning(s) for dead_code`                                     | 99-14 (todo `2026-12-20-clippy-ratchet-...`)                        |
| Windows | workspace, all targets                            | step 19, clippy ratchet: `unused_imports` 13 (no ceiling)                                     | `FAIL: 13 new warning(s) for unused_imports`                                | 99-14 (same todo)                                                   |
| Windows | workspace, all targets                            | step 19, clippy ratchet: `unused_mut` 1 (`gamelib-steambridge/src/clone/build.rs:750`)        | `FAIL: 1 new warning(s) for unused_mut`                                     | 99-14 (same todo)                                                   |
| all     | `src-tauri/Cargo.lock`                            | `cargo-deny`: RUSTSEC-2026-0649, -0650, -0659 (`serde_json`)                                  | `error[vulnerability]`                                                      | 99-14 (todo `2026-12-20-cargo-deny-...`)                            |
| all     | npm production dependencies                       | `pnpm-audit`: 4 high (`axios`, `plist`, `domutils` twice under `sanitize-html`), 8 moderate   | `12 vulnerabilities found`                                                  | **no owner**: 99-14 wants the audit green, but no task there does it |

No red is in a step that 99-15 removes. The sidecar build step passed on all three legs, and the sidecar startup smoke in `Test` passed.

#### Not measured in this round: `gamelib-steambridge` on Windows (99-24)

The last known result is stale (2026-12-17 to 2026-12-20): 37 lib test failures, two failures and a hang in `golden_drm_setup`.
The names are in `2026-12-20-rust-ci-test-failures-outside-phase-92-2.md`. Clippy compiled every workspace target on Windows in
this round, so the crate's test targets still compile there.

## Round 2

**The Rust test workflow is red on this commit on Ubuntu and Windows (macOS is green). The Windows multi-crate step hung until
its 60-minute limit, so 25 crates and 10 `gamelib-legendary` targets have no Windows result. The other four workflows are
green, and all seven push checks passed before the push.**

Commit: 8d15a868ca346efe5ee83f205d51269aca26aedb

Before the push, `origin/main` on GitHub was `7856dbca72d32f6f37475ad2533d05f1d1639bae` (read with `git ls-remote` on 2026-12-24), an ancestor of
this commit. `origin/main..C` holds **128 commits**, so the push is a plain fast-forward.

Phase 99 plans in the range: 99-01 (what followed the Round 1 push), 99-02 to 99-14, 99-24 and 99-25, plus the post-wave fixes
and two orchestrator commits (`c3408cee31`, `66d7cb9bef`). `src/backend` has no tracked file at C.

Other work in the range, which the push also publishes:

| Work                  | What it is                                                                        |
| --------------------- | --------------------------------------------------------------------------------- |
| quick 261223-ujg      | bottled Steam setup notice joins the toast stack; the deferred install resumes    |
| quick 261223-vkt      | `SteamTimeline` v004 in the bridge shim                                           |
| quick 261224-854      | sideloaded Wine games are raised by folder, not exe name                          |
| `ad1decdce9`          | Humble: retry the Steam refresh after a key redeem until the new game appears     |
| `8c18dcd4d7`          | depot: higher test `wait_for` ceiling                                             |
| phase 96.3, todo docs | planning documents only                                                           |

### Pre-push checks

Run on 2026-12-24 on macOS (arm64), in the plan's own worktree after `pnpm install --frozen-lockfile`. Node 22.23.4,
pnpm 10.28.0. These are the seven commands of `.husky/pre-push` as it stands at C.

| Check                             | Exit | Note                                                |
| --------------------------------- | ---- | --------------------------------------------------- |
| `pnpm codecheck`                  | 0    |                                                     |
| `pnpm lint`                       | 0    | 0 errors; warnings only                             |
| `pnpm prettier`                   | 0    |                                                     |
| `pnpm i18n --fail-on-update`      | 0    | run after the others; left no change in the tree    |
| `pnpm find-deadcode`              | 0    |                                                     |
| `pnpm jest-mock-ceiling`          | 0    | 582 calls in 149 files                              |
| `pnpm gameinfo-narrowing-ceiling` | 0    | 569 files scanned, 31 allowlisted                   |

Beside the hook: `pnpm planning-gates` passed 12 of 12. Jest and the Rust tests were not run in this task.

### Operator answer

Task 2 asked on 2026-12-24 whether to push this commit. Option chosen: "Push, and one more" (push this commit now, and one
more push within 99-26 for small CI fixes without asking again). The orchestrator pushed `8d15a868ca`, a fast-forward with the
hook active. The plan's executor pushed nothing.

### CI

| Workflow                     | Job / OS                    | Run id                          | Conclusion |
| ---------------------------- | --------------------------- | ------------------------------- | ---------- |
| Rust test (`rust-test.yml`)  | cargo-test (macos-latest)   | 51430043928 (job 158920293583)  | success    |
| Rust test (`rust-test.yml`)  | cargo-test (ubuntu-latest)  | 51430043928 (job 158920293575)  | failure    |
| Rust test (`rust-test.yml`)  | cargo-test (windows-latest) | 51430043928 (job 158920293088)  | failure    |
| Test                         | ci                          | 51430043939                     | success    |
| Lint                         | lint                        | 51430044054                     | success    |
| Code check                   | codecheck                   | 51430043956                     | success    |
| Supply-chain audit           | pnpm-audit, cargo-deny      | 51430043909                     | success    |

Dependabot's own update runs 51430146398 and 51430145920 also failed. They are GitHub's jobs, not a workflow of this
repository: both ended `security_update_not_possible` (`http-cache-semantics`, and the non-production `domutils` 3.2.2).
Owner: todo `2026-12-24-dependabot-cannot-raise-http-cache-semantics-and-domutils.md`.

#### Which Rust steps ran, per OS

| Step of `rust-test.yml`                     | macOS      | Ubuntu                         | Windows                                                  |
| ------------------------------------------- | ---------- | ------------------------------ | -------------------------------------------------------- |
| `-p gamelib-safety -p gamelib-testutil`     | passed     | passed (109)                   | **failed** (99 passed, 1 failed)                         |
| `-p gamelib-proc`                           | passed     | passed (115)                   | passed (77)                                              |
| the other crates, `--no-fail-fast`          | passed     | **failed** (9183 passed, 1)    | **hung** to the 60-minute limit (3519 passed, 5 failed)  |
| static codec linkage (`gamelib-depot-cli`)  | passed     | passed                         | passed                                                   |
| `cargo check --all-targets`                 | Linux only | passed                         | Linux only                                               |
| `--bin gamelib-shell`                       | passed     | passed (2149, 3 ignored)       | passed (2098, 4 ignored)                                 |
| clippy ratchet                              | passed     | not on Linux                   | passed                                                   |

Every red of Round 1 is green on macOS and Ubuntu, and the Windows shell tests and clippy ratchet are green.

Never ran on Windows, because the step hung in `gamelib-legendary`'s `idle_bound` target:

- `gamelib-legendary`: `idle_bound` onward, 10 of its 31 targets.
- 25 crates: `legendary-cli`, `log`, `nile`, `nile-cli`, `scan`, `scan-cli`, `shortcuts`, `sideload`, `signin`,
  `steambridge`, `steambridge-cli`, `steamcm`, `steamcm-cli`, `steamfiles`, `steamfiles-cli`, `steaminstall`, `steamlaunch`,
  `steamlib`, `steampoll`, `steampoll-cli`, `steamsvc`, `store`, `store-cli`, `wine`, `wine-cli`.

`move_install_real` runs 0 tests on Windows (the file is `#![cfg(unix)]`).

#### Red tests

No production defect was found behind any of them.

| OS      | Crate and target                           | Test                                                        | First line of the failure                          | Verdict and owner                                                     |
| ------- | ------------------------------------------ | ----------------------------------------------------------- | -------------------------------------------------- | --------------------------------------------------------------------- |
| Ubuntu  | `gamelib-steambridge` `two_sessions`       | `a_launch_held_inside_its_helper_ensure_never_delays_...`   | panicked at `two_sessions.rs:179:5`                | test (200 yields against a plain thread); 99-26 `2ef310ab9a`                |
| Windows | `gamelib-legendary` `idle_bound`           | `the_overlay_check_ends_a_silent_child_with_a_timeout`      | none: ran until the step limit                     | test (paused clock over a real silent child); 99-26 `cf57d6decc`          |
| Windows | `gamelib-safety` `golden_protected_roots`  | `every_recorded_case_replays`                               | `setting-equals-user-folder.json`                  | test (inputs with two separators); 99-26 `d35668f42a`                    |
| Windows | `gamelib-launch` lib `move_install::tests` | `a_move_from_the_new_folder_into_the_other_leftover_...`    | `code: 123, kind: InvalidFilename`                 | test (unix mover over `C:` paths); 99-26 `1d06e09903`                     |
| Windows | `gamelib-launch` lib `move_install::tests` | `a_second_move_to_another_folder_keeps_the_first_...`       | `code: 123, kind: InvalidFilename`                 | test, same cause; 99-26 `1d06e09903`                                      |
| Windows | `gamelib-launch` lib `move_install::tests` | `the_record_is_written_before_the_first_file_and_...`       | `code: 123, kind: InvalidFilename`                 | test, same cause; 99-26 `1d06e09903`                                      |
| Windows | `gamelib-launch` lib `move_install::tests` | `the_fallback_fills_a_folder_it_may_merge_into_and_...`     | `a folder or file with its name already exists`    | test (`mv` fallback is the unix mover's; unix only now); 99-26 `1d06e09903` |
| Windows | `gamelib-app` `golden_files`               | `every_files_golden_replays`                                | `classify-posix-bundle-directory` (shape, reveal)  | test (a Windows temp path read as posix); 99-26 `54e2f054c4`             |

Fixed by the same plan, not red in this round:

| Where                                             | How it was found                                  | Verdict and owner                                                 |
| ------------------------------------------------- | ------------------------------------------------- | ----------------------------------------------------------------- |
| `gamelib-legendary` `watcher`                     | cross-built binary under Wine                     | test (`drain(ZERO)` race); `bda29245e8`                              |
| `gamelib-steamlib` lib `census`                   | cross-built binary under Wine                     | test (`/` compared with `\`); `ae54064cbc`                          |
| `gamelib-sideload` `golden_launch`                | cross-built binary under Wine                     | test (a unix-only error expected on Windows); `a52bee35b9`        |
| `gamelib-steambridge` `golden_session_monitor`    | product threads slowed 30 ms, whole crate run     | test (5 ms quiet window against a plain thread); `69a4422bf8`          |

#### Not proved by this round

- None of the fixes above has run on a real Windows or Linux machine. The second push does that.
- The Ubuntu `two_sessions` race did not reproduce under load on macOS (0 of 500 runs, before and after the fix). It does
  reproduce every time with the awaited thread slowed by 20 ms, and the fixed test passes then.
- The crates that never ran were cross-built for `x86_64-pc-windows-gnu` and run under Wine 11.21, which is a stand-in, not
  Windows (CI builds `msvc`). These targets fail under Wine, are left unchanged, and were last green on real Windows in an
  earlier run: `nile-cli` `cli` (needs PowerShell), `shortcuts` `golden_windows` (PowerShell), `steamfiles` lib
  (`concurrent_writers`, permission denied), `steampoll` `acf_copies_security` and `win_live`, `wine` `golden_dxmt`,
  `golden_dxvk` and `golden_runtimes` (need a real `tar`). `nile` and `wine`'s runtime manager changed since that run.

## Round 3

**All three systems are green on this commit, in every Rust step, and the other four workflows are green. macOS needed three
attempts: GitHub gave the job no runner on the first two.**

Commit: f28bf5b26ca89ef114ecac1a7dee9966620af60e

It is `8d15a868ca` plus the 11 commits of 99-26: the Round 2 records, nine test fixes and two closed todos. The orchestrator
pushed it, using the one further push Round 2's answer covered. The plan's executor pushed nothing and read `origin/main` with
`git ls-remote` afterwards. The pre-push hook ran on this push (the orchestrator's push log records `pre-push: checks passed`
for `8d15a868ca..f28bf5b26c`); `--no-verify` was not used.

### CI

| Workflow                    | Job / OS                               | Run id                         | Conclusion |
| --------------------------- | -------------------------------------- | ------------------------------ | ---------- |
| Rust test (`rust-test.yml`) | cargo-test (ubuntu-latest), attempt 1  | 51460277477 (job 159023601185) | success    |
| Rust test (`rust-test.yml`) | cargo-test (windows-latest), attempt 1 | 51460277477 (job 159023600900) | success    |
| Rust test (`rust-test.yml`) | cargo-test (macos-latest), attempt 1   | 51460277477 (job 159023600483) | cancelled  |
| Rust test (`rust-test.yml`) | cargo-test (macos-latest), attempt 2   | 51460277477 (job 159052363369) | cancelled  |
| Rust test (`rust-test.yml`) | cargo-test (macos-latest), attempt 3   | 51460277477 (job 159061807311) | success    |
| Test                        | ci                                     | 51460277657                    | success    |
| Lint                        | lint                                   | 51460277365                    | success    |
| Code check                  | codecheck                              | 51460277478                    | success    |
| Supply-chain audit          | pnpm-audit, cargo-deny                 | 51460278002                    | success    |

**The macOS attempt 1 cancellation.** The job was queued at 23:08:17Z on 2026-12-23 and cancelled at 23:23:20Z with no runner
and 0 steps. Its annotations: "The job was not acquired by Runner of type hosted even after multiple attempts" and "Due to
capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times". No step ran, so no code failed.
The orchestrator re-ran only that job as attempt 2.

**Attempt 2 ended the same way.** Job 159052363369 was queued at 00:00:23Z on 2026-12-24 and cancelled at 00:15:25Z with no
runner and 0 steps, with the same two annotations. It was not re-run again, and nothing was changed because of it.

**Attempt 3 ran and passed.** The orchestrator re-ran the job once more. Job 159061807311 got a runner, ran from 00:27:45Z to
00:50:35Z and passed every cargo step and the clippy ratchet, so the run's conclusion is now `success`. The Ubuntu and Windows
results are attempt 1's, carried over.

#### Which Rust steps ran, per OS

Totals are summed from each job log's `test result` lines.

| Step of `rust-test.yml`                    | macOS                 | Ubuntu                  | Windows               |
| ------------------------------------------ | --------------------- | ----------------------- | --------------------- |
| `-p gamelib-safety -p gamelib-testutil`    | passed (109)          | passed (109)            | passed (100)          |
| `-p gamelib-proc`                          | passed (115, 1 ign.)  | passed (115, 1 ignored) | passed (77)           |
| the other crates, `--no-fail-fast`         | passed (9186, 8 ign.) | passed (9184, 8 ign.)   | passed (8177, 9 ign.) |
| static codec linkage (`gamelib-depot-cli`) | passed                | passed                  | passed                |
| `cargo check --all-targets`                | Linux only            | passed                  | Linux only            |
| `--bin gamelib-shell`                      | passed (2177, 2 ign.) | passed (2149, 3 ign.)   | passed (2098, 4 ign.) |
| clippy ratchet                             | passed                | not on Linux            | passed                |

| OS      | Test binaries and doc-test runs | Passed | Failed | Ignored |
| ------- | ------------------------------- | ------ | ------ | ------- |
| Ubuntu  | 599                             | 11557  | 0      | 12      |
| Windows | 599                             | 10452  | 0      | 13      |
| macOS   | 599                             | 11587  | 0      | 11      |

#### What Round 2 did not reach on Windows ran this time

All 565 test binaries of the earlier `x86_64-pc-windows-gnu` cross-build (which excluded the shell) printed a result in the
Windows log, and so did the shell's.

- `gamelib-legendary`: `idle_bound`, the 10 test binaries after it and the doc tests (75 passed). Its other 20 ran in Round 2.
- The 25 crates, none of which had a result in Round 2: 4579 passed, 0 failed, 6 ignored. By crate, passed (ignored):
  `legendary-cli` 14, `log` 94, `nile` 231, `nile-cli` 8, `scan` 107, `scan-cli` 5, `shortcuts` 280, `sideload` 62,
  `signin` 17, `steambridge` 1432 (1), `steambridge-cli` 27, `steamcm` 312 (4), `steamcm-cli` 7, `steamfiles` 155,
  `steamfiles-cli` 4, `steaminstall` 170, `steamlaunch` 256, `steamlib` 180, `steampoll` 564 (1), `steampoll-cli` 11,
  `steamsvc` 184, `store` 176, `store-cli` 9, `wine` 269, `wine-cli` 5.

This includes `gamelib-steambridge`, which Rounds 1 and 2 did not measure on Windows (99-24). The eight targets that failed
under Wine in Round 2 passed on real Windows.

#### The fixed tests

| Test                                                                        | Red in Round 2 on | macOS | Ubuntu | Windows                                          |
| --------------------------------------------------------------------------- | ----------------- | ----- | ------ | ------------------------------------------------ |
| `two_sessions` `a_launch_held_inside_its_helper_ensure_...`                 | Ubuntu            | ok    | ok     | **not run**: the file is `#![cfg(unix)]`         |
| `idle_bound` `the_overlay_check_ends_a_silent_child_with_a_timeout`         | Windows           | ok    | ok     | ok                                               |
| `golden_protected_roots` `every_recorded_case_replays`                      | Windows           | ok    | ok     | ok                                               |
| `move_install` `a_move_from_the_new_folder_into_the_other_leftover_resumes` | Windows           | ok    | ok     | ok                                               |
| `move_install` `a_second_move_to_another_folder_keeps_...`                  | Windows           | ok    | ok     | ok                                               |
| `move_install` `the_record_is_written_before_the_first_file_...`            | Windows           | ok    | ok     | ok                                               |
| `move_install` `the_fallback_fills_a_folder_it_may_merge_into_...`          | Windows           | ok    | ok     | **not run**: `#[cfg(unix)]` since `1d06e09903`   |
| `golden_files` `every_files_golden_replays`                                 | Windows           | ok    | ok     | ok                                               |
| `watcher` `cancelling_the_token_stops_the_task_...`                         | not red           | ok    | ok     | ok                                               |
| `census` `the_resume_breadcrumb_names_the_in_progress_folder`               | not red           | ok    | ok     | ok                                               |
| `golden_launch` (sideload) `only_an_absolute_path_that_is_certainly_...`    | not red           | ok    | ok     | ok, without the file-in-the-way case (unix only) |
| `golden_session_monitor` `the_session_monitor_goldens_replay_...`           | not red           | ok    | ok     | **not run**: the file is `#![cfg(unix)]`         |

`two_sessions`, the `mv` fallback test and `golden_session_monitor`, which do not run on Windows, ran and passed on macOS
(attempt 3).

#### What still has no Windows result

- 1162 tests that ran on Ubuntu are compiled out on Windows (58 run on Windows only). By crate: `steambridge` 378, `engine`
  289, `wine` 85, `launch` 78, `steamlaunch` 62, `steaminstall` 57, `proc` 56, the shell 56, `depot` 24, `steampoll` 12,
  `safety` 10, and 55 in 15 other crates. Whole files are among them, for example `move_install_real` (0 tests on Windows),
  `two_sessions`, `golden_session_monitor`, `golden_launch_flow` and `session_reactions_rig`. Most gates predate the Round 1
  commit. Since then 99-14 added some (`8973634bc3`), and this plan added one (the `mv` fallback) and moved one assertion
  behind one. No `#[ignore]` was added.
- The 13 tests marked `#[ignore]` on Windows (live services, a real desktop, helper and manual tools).
- One green run does not show that a timing-dependent test is fixed. The flaky-test todos stay open.

#### Todos this round proves fixed

Moved to `.planning/todos/completed/`, each naming run 51460277477: `2026-12-08-steamlaunch-paradox-launcher-test-red-on-windows-ci`,
`2026-12-17-steambridge-unit-tests-red-on-windows-once-it-compiles` and `2026-12-20-rust-ci-test-failures-outside-phase-92-2`
(its `golden_drm_setup` hang included: 6 of 6 passed on Windows).

## Round 4

Plan 99-18. Local checks on the merged result of waves 1 to 8, commit `248588e2ab`, macOS (Apple Silicon), 2026-12-24. The commits after it change
only `.planning/`.

| Command | Exit | Result |
|---|---|---|
| `pnpm codecheck` | 0 | |
| `pnpm lint` | 0 | |
| `prettier --check` (every tracked file) | 0 | `pnpm prettier` itself also scans the untracked `GameLib-gate-target/` in the main checkout; the push hook runs from a clean worktree |
| `pnpm i18n --fail-on-update` | 0 | no file changed |
| `pnpm find-deadcode` | 0 | |
| `pnpm jest-mock-ceiling` | 0 | |
| `pnpm gameinfo-narrowing-ceiling` | 0 | |
| `pnpm test:ci` (as two parallel jest runs over all five projects) | 0 | Meta 4664 passed, 18 skipped; Common, Frontend, Preload, Relay 8681 passed |
| `pnpm planning-gates` | 0 | |
| `pnpm check:ipc-contract` | 0 | |
| `pnpm audit --prod --audit-level high` | 0 | |
| `pnpm exec vite build` | 0 | |
| `cargo fmt --all -- --check` | 0 | |
| `cargo test --workspace --no-fail-fast` | 0 | 600 result lines, 11637 passed, 0 failed, 11 ignored |
| `cargo +1.99.1 clippy --workspace --all-targets` and the ratchet | 0 | |
| `cargo deny check advisories` | 0 | |

No red, so no open row from this Mac. The push holds 95 commits since `f28bf5b26c` and the planning commits after them. They include work of other
sessions that CI has never read: the Epic boot fixes, quick quits, failed settings writes, starting a sideloaded Apple system app, and the test batch
261224-fj8.

Pushed 2026-12-24 as `ce5108d5f0` (96 commits, hook active, no `--no-verify`). Operator's answer: push and dry run, for all rounds of this plan, three at most.

| Workflow | System | Run / job | Conclusion | Duration |
|---|---|---|---|---|
| `test.yml` | Linux | 51491220827 | success | |
| `lint.yml` | Linux | 51491220898 | success | |
| `codecheck.yml` | Linux | 51491220887 | success | |
| `audit.yml` | Linux | 51491220841 | success | |
| `rust-test.yml` | Ubuntu | 51491220969 / 159127279424 | success | 20 min (workspace step 14) |
| `rust-test.yml` | macOS | 51491220969 / 159127279283 | success | 24 min (workspace step 17) |
| `rust-test.yml` | Windows | 51491220969 / 159127278900 | success | 31 min (workspace step 23, limit 60) |

Three Dependabot update jobs on the same commit failed (51491270237, 51491270020, 51491270145). They are GitHub's own; not investigated.

## Release dry run

Run 51495888576, `workflow_dispatch` with `dry_run=true`, commit `ce5108d5f0`, 2026-12-24. The list of tags and the list of releases were the same
before and after.

| System | Job | Inspection | `package bytes=` | v0.15.6 |
|---|---|---|---|---|
| Windows | 159142584360 | files=245 bytes=157308170 findings=0 clean | 96059970 (setup.exe) | 119639793 |
| Linux | 159142584746 | files=518 bytes=343191784 findings=0 clean | 133261816 (AppImage) | 176953848 |
| macOS | 159181292014 | files=1038 (two trees of 519) bytes=291067249 findings=0 clean | 65737621 (dmg), 66312088 (app.tar.gz) | 104362732, 106083534 |

- **Control:** exit 0 needs a control that shows every needle, so the runner's own Node showed all three on each system.
- **macOS signature:** `valid on disk` and `satisfies its Designated Requirement`; Gatekeeper `accepted`, `source=Notarized Developer ID`; stapler
  `The validate action worked!`. The Windows package is unsigned, as before (no certificate).
- **macOS attempts:** attempts 1 to 3 got no runner (0 steps, "not acquired by Runner of type hosted"), so no code ran. Attempt 4 was the first that
  ran, and it passed. Windows and Linux are from attempt 1.
- **A2 confirmed:** `7z` on `windows-latest` unpacks the installer. **A3 confirmed:** both bundle paths are right. **A4 confirmed:** the Node of each runner
  holds all three needles, and no bundled helper holds one.
- **Floors:** `--min-files` is now half of the measured count: 122 Windows, 259 Linux, 259 per tree on macOS.

## Round 5

Pushed 2026-12-24 as `4bde43d01e` (one commit: the measured floors, workflow comments and this log). Hook active.

| Workflow | System | Run / job | Conclusion | Duration |
|---|---|---|---|---|
| `test.yml` | Linux | 51512337701 | success | |
| `lint.yml` | Linux | 51512337652 | success | |
| `codecheck.yml` | Linux | 51512337678 | success | |
| `audit.yml` | Linux | 51512337749 | success | |
| `rust-test.yml` | Ubuntu | 51512337661 / 159212925474 | success | 21 min |
| `rust-test.yml` | Windows | 51512337661 / 159212866313 | success | 35 min |
| `rust-test.yml` | macOS | 51512337661 / 159212863338 | success | 20 min; attempt 2, attempt 1 got no runner (0 steps) |

The dry run was on `ce5108d5f0`. The candidate differs from it only in the inspection floors, comments in `release-tauri.yml` and planning files, so the
three new floors have not run on a runner; the tagged build of 99-19 checks them. No red was open at the end; two of the three allowed rounds were used.

Release candidate: `4bde43d01e`

## Round 6

Pushed 2026-12-24 as `43efad819e` (the 0.16.0 version bump, the release checker and the changelog wording of 99-19). Hook active.

| Workflow | System | Run / job | Conclusion |
|---|---|---|---|
| `test.yml` | Linux | 51522506735 | success |
| `lint.yml` | Linux | 51522506797 | success |
| `codecheck.yml` | Linux | 51522506740 | success |
| `audit.yml` | Linux | 51522506651 | success |
| `rust-test.yml` | Ubuntu | 51522506696 / 159248210755 | success |
| `rust-test.yml` | Windows | 51522506696 / 159248210098 | success |
| `rust-test.yml` | macOS | 51522506696 / 159248208195 | **failure**; attempt 2, attempt 1 got no runner |

The red: `gamelib-steambridge --test golden_session_reactions`, `a_tampered_recording_fails_the_replay_naming_the_case`. The tests of that
file run in parallel and share one log recorder. A neighbouring test's line ("overlay attach: not attached within 3s") was logged while this
test's replay was recording, and was taken for the replay's own. It is a fault of the test, not of GameLib, and it depends on timing.

The fix: the recorder takes only lines logged by the replay's own thread. The new test `a_line_from_another_thread_is_not_taken_into_a_replay`
fails without that check and passes with it. Locally on macOS: 400 runs of the test file with no failure, the crate 1832 passed, 0 failed,
1 ignored, rustfmt and clippy clean. It has not run in CI yet. The red job was not run again to turn it green.

`43efad819e` is not a release candidate, and no tag was made on it.

## Round 7

Pushed 2026-12-24 as `29a32b57d6` (the test fix of Round 6 and this log). Hook active.

| Workflow | System | Run / job | Conclusion |
|---|---|---|---|
| `test.yml` | Linux | 51533878711 | success |
| `lint.yml` | Linux | 51533878704 | success |
| `codecheck.yml` | Linux | 51533878797 | success |
| `audit.yml` | Linux | 51533878716 | success |
| `rust-test.yml` | Ubuntu, Windows | 51533878705 | success |
| `rust-test.yml` | macOS | 51533878705 / 159298692537 | success; attempt 3, attempts 1 and 2 got no runner (0 steps) |

A Mac job that gets no runner is cancelled by GitHub after 15 minutes. Most of the others started within seconds, so a retry is made at once, with no pause.

The macOS job's own steps also ran on the operator's Mac on the same commit: vite build, the three `cargo test` steps (109, 118 and 11638 passed, 0 failed),
the codec linkage check and the clippy ratchet on 1.99.1, all exit 0. On that result the operator allowed the tag before GitHub's macOS job had
ended; that job then passed too.

Release commit: `29a32b57d6`
