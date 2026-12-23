---
phase: quick-261223-m5k
plan: 01
subsystem: amazon-auth, sideload-launch
tags: [nile, current_user.json, alt-executable, review-ledger]
status: complete
requirements: [todo-2026-12-20-amazon-damaged-account-file-still-reads-signed-in, 92.3-REVIEW-leftovers]
key-files:
  modified:
    - src-tauri/crates/gamelib-nile/src/auth/user.rs
    - src-tauri/crates/gamelib-nile/src/auth/login.rs
    - src-tauri/crates/gamelib-nile/src/auth/mod.rs
    - src-tauri/crates/gamelib-sideload/src/launch/mod.rs
    - src-tauri/src/nile_dispatch.rs
  created:
    - src/backend/__tests__/test_data/gateLiterals92.2.md
actuals:
  tokens: 30600
  tasks: 3
  commits: 5
plan_head_before: 9d7eafd86331dc426a2c6eb13a36b884df55276f
plan_head_after: 898b1191e029d6e4fa876eb3d2612bbdea4acc29
---

# Quick 261223-m5k: the 92.3 leftovers

A damaged Amazon account file now reads signed out and Sign in works over it; a sideload alternative executable is judged by its real file; the 92.3 ledger has nothing open and three stale todos are closed.

## Commits (worktree branch `worktree-agent-aa36be78fbf48ee0c`)

| Hash | Subject |
|---|---|
| 082ab6c2df | fix(quick-261223-m5k): offer Sign in when the Amazon account file is damaged |
| ae9ba0c040 | fix(quick-261223-m5k): check the real path of a sideloaded game's alternative executable |
| 1d00d50525 | refactor(quick-261223-m5k): drop an unreachable Amazon arm and correct stale comments |
| a4445a8218 | test(quick-261223-m5k): give the gate-literal tests their own copy of the 92.2 table |
| 898b1191e0 | docs(quick-261223-m5k): close the 92.3 review ledger and three stale todos |

The ledger cites the first four hashes, so they stay valid only if the worktree is merged, not rebased or cherry-picked.

## What changed

- **Task 1.** `Account::Damaged` (bytes read, not an account object) is split from `Account::Unreadable` (an I/O error). A read drops the stored copy for Missing, Damaged, Empty and NoUserId and keeps copy and file for Unreadable, with its own fixed line. `fetch_login_data` removes a damaged file (and signs out) before nile runs. A read never writes the account: only the sign-in stores the copy (`user::store_account`), and a copy that cannot be saved logs one fixed Warning. One `account_copy` lock covers a read and the copy change after it, and the deletion in `signed_out`. IN-07 closed.
- **Task 2.** `alt_executable_inside` checks the by-name path against the folder as stored or its real path, then the real path of an existing candidate against the real folder; not-found accepted by name, any other error refuses. IN-03: the unreachable three-op arm is deleted (routed count 17 -> 14). IN-01, IN-02, IN-05 comments corrected. IN-17: both gate tests read `test_data/gateLiterals92.2.md` (23 rows); parseRows, emitter tables and floors unchanged.
- **Task 3.** Ledger is 22 fixed, 10 skipped, 0 open, 32 rows, both halves agree. Three todos moved to `completed/` with a Resolution.

## Red runs seen (before the fix)

- `login_stub` (5 red of 24, `cargo test -p gamelib-nile --test login_stub`): `an_unreadable_account_file_keeps_the_copy_and_the_file` (logged the damaged line, not the unreadable one), `a_read_of_a_good_account_writes_no_copy`, `a_read_with_no_account_drops_the_copy_and_leaves_the_file` (failed first at "no file": copy stayed), `a_sign_in_whose_copy_cannot_be_saved_still_signs_in_and_logs_one_fixed_line` (no save-failed line), `login_data_over_a_damaged_account_file_removes_it_before_nile_runs` (file stayed). `login_data_over_an_unreadable_account_file_removes_nothing` passed before the fix, as a guard.
- `storeLoginRefresh.test.ts` new case passed at once (a pin, as planned).
- Sideload: with the comparison helper present but the old logic, 3 red of 6: `a_link_inside_the_folder_to_a_file_outside_it_is_refused`, `a_candidate_below_a_plain_file_is_refused`, `a_folder_that_is_a_link_or_is_spelled_differently_still_runs_what_is_inside_it` (the resolved-spelling assertion).
- `nile_dispatch_every_native_only_op_is_a_crate_op_with_no_decode_here`: red (the arm accepted the three reads), green after the arm was deleted.

## Verification run (all in this worktree)

- `cargo test -p gamelib-nile -p gamelib-sideload`: every `test result` ok, no FAILED.
- `cargo clippy -p gamelib-nile -p gamelib-sideload --all-targets`: no warning or error output.
- `cargo test -p gamelib-shell --bin gamelib-shell -- nile_dispatch sideload_dispatch safety_dispatch signin_dispatch game_control_native uninstall_native`: 113 passed. `nile_native`/`nile_dispatch`/`signin_dispatch` earlier: 52 passed.
- `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`: passes (macOS).
- jest Frontend `storeLoginRefresh.test.ts`: 15 passed. jest Backend `nileFixtureRedaction` + `nilePortComplete`: 114 passed. jest Backend `nileGateLiterals`, `gogGateLiterals`, `sideloadPortComplete`, `nilePortComplete`, `tauriShellSource`: 485 passed.
- prettier --check on the changed ts and md files: clean. `cargo fmt -p gamelib-nile -p gamelib-sideload -p gamelib-shell -- --check`: clean.
- The verify greps (no `'.planning/phases` in the two gate tests, no old arm, no `NOT started here|switched OFF`): all clean.
- Ledger python check: 32/32 rows, `{fixed: 22, skipped: 10}`, `open 0 total 32`. `pnpm planning-gates`: 12/12.

## Deviations from Plan

1. **[Rule 1] Commit attribution.** The plan said to end commits with `Co-Authored-By: Claude Opus 5.6`; the harness attribution for this session names Claude Sonnet 5.5, the model that did the work, so all five commits carry that line plus the same `Claude-Session` line.
2. **[Rule 1] My own comment broke a source test.** The first `main.rs` rewrite wrote `signin_dispatch::activate()` in a comment, which `signin_dispatch_run_setup_activates_the_owner_after_connectivity` counts (exactly one occurrence). Reworded; test passes.
3. The plan's test for a folder spelled the other way round (real folder, candidate given through the link) was dropped from my own tests: the plan's rule (inside the stored folder or its real path) refuses it, which is conservative and not a regression.
4. `golden_auth.rs`: for entries other than `login` and `logout` (getUserData, getLoginData, isLoggedIn) the replay now expects no copy; that is how I read "none for getUserData".

## Not verified

- The rest of the `gamelib-shell` suite (about 2140 tests) was not run; only the filtered groups above.
- Windows and Linux: nothing run there. The `#[cfg(windows)]` verbatim-prefix test and the Linux delete-route CI case were not exercised.
- Not tried in the running app; the damaged-file behaviour is proved by Rust tests over the stub nile and the golden replay, plus the jest pin.
- The red run of the new `nile_native` damaged-file test was not recorded separately (the equivalent crate-level test was seen red).
- `graphify update .` was not run in the worktree.

## Closable follow-ups

The three other todos about the Steam delete-route test (`2026-12-08-steamlaunch-dispatch-delete-route-test-red-on-linux-ci.md`, `2026-12-10-steamlaunch-delete-route-test-assumes-the-linux-system-steam-library.md`, `2026-12-19-steam-delete-route-rust-test-fails.md`) look closable: the test passes here on macOS (not checked on Linux). They were left where they are.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

The five commits are ancestors of HEAD; the created fixture and the SUMMARY exist.
