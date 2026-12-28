---
phase: quick-261229-c3e
plan: 01
status: complete
subsystem: sign-in
tags: [epic, humble, amazon, i18n, ipc]
key-files:
  created:
    - src-tauri/crates/gamelib-humble/tests/login_refused.rs
    - src/frontend/components/UI/LanguageSelector/__tests__/flagsPerPlatform.test.tsx
  modified:
    - src-tauri/src/login_window/humble_open.rs
    - src-tauri/src/login_window/humble_helpers.rs
    - src-tauri/crates/gamelib-nile/src/auth/user.rs
    - src-tauri/crates/gamelib-nile/src/auth/probe.rs
    - src-tauri/crates/gamelib-nile/src/library/refresh.rs
    - src/frontend/screens/Login/components/Runner/index.tsx
    - src/frontend/components/UI/LanguageSelector/index.tsx
key-decisions:
  - "Only Humble's raw JSON 403 counts as a refused sign-in page"
  - "A missing Amazon token file outranks what the probe or an unhealthy sync said"
  - "Logout on an expired tile is Humble only"
tech-stack:
  added: ["md-5 0.10 in gamelib-nile (already locked by gamelib-info)"]
commits: 4
plan_head_before: 2d5ac6e166
plan_head_after: bf7c6ca283
completed: 2026-12-29
---

# Quick 261229-c3e: Sign-in fixes Summary

Removed Epic's code sign-in form, made a refused Humble sign-in page say so and let an expired Humble account log out, marked
an Amazon account with no token file as expired, and dropped flags from the Windows language list.

## Commits

| Commit | What |
| --- | --- |
| 31d7ff0fe2 | Task 1: Epic's code sign-in form removed |
| de2a3f4406 | Task 2: Humble refused page, Logout on an expired tile |
| 80d57c75c9 | Task 3: Amazon missing token is expired, no flags on Windows |
| bf7c6ca283 | Second renderer-channel floor lowered (missed in Task 1) |

## Checks

Each new behaviour test was seen failing before its fix. The exception is the guard "a sync a sign-in overtook sends no
missing-token verdict", which also passes without the change.

- Full Jest run at 80d57c75c9: 13559 passed, 2 failed, 29 skipped. Both failures were the channel floor fixed in bf7c6ca283;
  that suite and `genIpcContract` then passed 33/33. The full run was not repeated.
- The five catalog meta suites: 396/396.
- `cargo test` for gamelib-core, gamelib-humble, gamelib-nile, gamelib-shell: 3005 passed, 0 failed.
  gamelib-nile with gamelib-nile-cli: 292 passed, 0 failed.
- clippy `-D warnings`, those four crates, host: clean. Windows GNU: see Deferred issues.
- `lint`: 0 errors, 237 warnings. `planning-gates`: 12/12. `codecheck`, `check:ipc-contract`, `find-deadcode`,
  jest-mock ceiling: pass. `lint-translations`: 0 hard failures (run after Task 2).
- prettier and rustfmt: clean on the paths written.

## Deviations from the plan

1. [Rule 3] `meta/genIpcContract.ts` (not in `files_modified`): `SNAPSHOT_CHANNELS_FLOOR` 229 to 227, because removing the two
   link channels left 228 renderer channels.
2. [Rule 1] `meta/__tests__/nativeChannelOwnership.test.ts` (not in `files_modified`): the same floor, 229 to 227. Task 1's
   verify did not run this suite, so commits 31d7ff0fe2 to 80d57c75c9 fail it on their own.
3. `loginInFlightUiReachability.test.tsx`: the end marker of the `handleLogin` source slice changed, not only comments.
4. A stale comment about the removed form's paste was corrected in `app_shell_native.rs`.
5. Plan addition 3 expected no Retry on the refused panel. That holds for `HumbleLoginSurface`; `TauriLoginPanel` on the
   `/loginweb` route does show Retry, because it falls back to a reload.
6. `CARGO_TARGET_DIR=/private/tmp/b2-target-c3e` as the task asked, not the plan's in-tree target.
7. Extra proof for Task 2: the exact page script was run in a throwaway WKWebView, and its output is recorded as a test.

## Deferred issues

clippy for `x86_64-pc-windows-gnu` with `-D warnings` fails on four `dead_code` errors in gamelib-shell:
`website_data_record_matches_domain`, `single_instance_socket_path`, `single_instance_dir`, `wake_lock_reason`. This work did
not touch those items or their callers; the base commit was not built to confirm it. With `-A dead_code` the Windows run is
clean.

## Risk to know about

The Amazon check relies on nile's token file name (`<md5 of user id>.enc`, taken from the plan). A nile that names it
differently would read as expired.

## Known stubs

None.

## Live checks

None were run; all are open. The app was not started. Launch with `pnpm tauri:dev`.

- macOS
  1. Manage Accounts: Epic shows one tile. Sign out of Epic and in again through the login window.
  2. Language list on the sign-in screen: flags still show.
  3. Humble with an expired session: Reconnect and Logout in one row without clipping, default and one light theme. Logout
     asks first; after Yes the tile reads signed out and the log has a `Humble disconnect: cleared` line.
  4. Ordinary Humble sign-in with the second factor works and never shows the refused message.
  5. Amazon: quit, move the `.enc` file out of `nile_config/nile`, start, refresh. The tile reads Reconnect. Put the file
     back and refresh, or sign in again, and it reads Connected.
  6. The refused message only appears if Humble blocks again. If it does, note the time and the rule id from the log.
- Windows: the language list shows names only, on the sign-in screen and in Settings; checks 1 and 4.
- Linux: the list keeps its flags where the system has an emoji font; checks 1 and 4.

## Self-Check: PASSED

The two created files exist, and commits 31d7ff0fe2, de2a3f4406, 80d57c75c9 and bf7c6ca283 are ancestors of HEAD.
