---
created: 2026-12-23T00:00:00.000Z
title: "Six red checks on main found by the 98.3 validation"
area: testing
files:
  - src-tauri/src/game_control_native.rs
  - src-tauri/src/downloads_host.rs
  - src-tauri/src/launch_dispatch.rs
  - src-tauri/src/main.rs
  - src-tauri/src/steamsvc_dispatch.rs
  - src/frontend/state/__tests__/SteamRequestNotice.test.ts
severity: medium
platform: any
ready: code
---

## Problem

`/gsd-validate-phase 98.3` found these red on main on 2026-12-23 (Rust at `ecb88a1668`, jest at `46d510d3cb`, lint at
`ecb88a1668`, macOS arm64). None is a 98.3 behaviour. Each Rust failure repeated in two builds and when run alone.

1. **Product code, privacy.** `shellLogCategoryOnly.test.ts`: `game_control_native.rs:638` logs
   `quit: a stop failed: {error}`, raw error text, which the category-only rule forbids. From `9084c3d373` (98.5-19).
2. **Stale test.** `downloads_host::tests::a_steam_cancel_delete_answers_what_the_delete_function_answered` expects `Refused`
   for the reason `install restarted`. `cbe2d9d43d` (90.3 WR-03) made that `NothingToDelete` on purpose.
3. **Stale source pin.** `launch_dispatch::tests::the_installed_context_carries_the_funnel_shell_over_the_shells_own_functions`
   looks for `wake_lock::wake_lock_start(kind)`. `cf284bd121` changed the call to `wake_lock_start_shared(kind)`.
4. **Missing list entries.** `tests::shell_source_files_names_every_shell_module_file`: `deep_link_diag.rs` (98.5-17),
   `deep_link_intake.rs` (98.5-24) and `game_in_flight.rs` (261223-gus) are not in `SHELL_SOURCE_FILES`/`SHELL_SOURCE`, so the
   source gates that read the list do not see them.
5. **Old, cause unknown.**
   `steamsvc_dispatch::tests::a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes`: "the 4 bytes
   never reached the .part" after 10 s. Known since 2026-12-09 (`91.1` `deferred-items.md`); 91.1-24 records it green on CI.
6. **Lint error.** `SteamRequestNotice.test.ts:259`, `no-unnecessary-type-assertion`. It fails the tests scope of `pnpm lint`.

## Solution

1: log a fixed category, not the error. 2 and 3: update the expectation to the new behaviour. 4: add the three files to both
lists, then fix whatever the source gates report in them. 5: find out why the partial body is not on disk on this Mac before
changing the test. 6: remove the assertion.

## Resolution (2026-12-23)

Items 1 to 4 were fixed by quick 261223-pjm (item 2 by `6dfdf1fb1b`), item 6 by `7856dbca72`. Item 5 was not changed and its cause was
not found: it passes in the full local workspace run and in the macOS job of `Rust test` run 51280648831 (`99-CI-LOG.md`, Round 1).
Reopen it as its own todo if it fails again.
