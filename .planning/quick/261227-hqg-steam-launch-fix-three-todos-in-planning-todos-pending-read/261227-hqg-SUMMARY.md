---
phase: quick-261227-hqg
plan: 01
status: complete
subsystem: steam-launch
tags: [steam, launch-watch, notices, play-time]
requires:
  - existing steamRequestNotice channel and shared NoticeSeq
  - steampoll_acf_read_update and steampoll_read_running_app_id
provides:
  - launch-steam-updating, launch-steam-other-account and launch-not-started notices
  - read_loginusers_current_id64
  - future Steam last-played times capped at now
affects:
  - gamelib-steamlaunch watch end
  - game page footer line and tooltip
key-files:
  created:
    - src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
    - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
    - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
    - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
    - src-tauri/crates/gamelib-steamfiles/src/readers.rs
    - src/common/types/steam.ts
    - src/frontend/state/SteamRequestNotice.ts
    - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
    - src/frontend/screens/Game/GamePage/playTimeSummary.ts
    - src/frontend/screens/Game/GamePage/usePlayTime.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
decisions:
  - "The miss is decided only when the start window ends the search: updating now, then other account, then pending with bytes left, then the plain notice"
  - "One account source on every OS: loginusers.vdf, as a SteamID64 number only"
commits: 4
plan_head_before: 0b136719465caa28b076599e5f43236467e20734
plan_head_after: b846e77f3c
completed: 2026-12-27
---

# Quick 261227-hqg: Steam launch, three fixes

A Steam launch whose start window ends with no game now shows one toast (Steam is updating it, Steam
is on another account, or it did not seem to start), and the game page no longer shows a last-played
time in the future. No live check was run; the ones owed are listed below.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | 307ac1f989 | The notice at the end of the start window, with the updating case |
| 2 | 34792f136a | The other-account case and the loginusers.vdf id reader |
| 3 | dbc071704f | Cap a future Steam last-played time at now |
| fix | b846e77f3c | Clippy: a no-op as_ref in the Task 2 reader |

## Verification

| Command | Result |
| ------- | ------ |
| `cargo test -p gamelib-steamfiles -p gamelib-steamlaunch` | baseline on 0b13671946 green; final 494 passed, 0 failed |
| `cargo fmt -p gamelib-steamfiles -p gamelib-steamlaunch -- --check` | exit 0 |
| jest, the plan's Task 1, 2 and 3 files | 136/136, 122/122, 62/62 |
| `pnpm test` (whole suite) | exit 0; 13365 passed, 29 skipped; 664 suites passed, 2 skipped |
| `pnpm codecheck` | exit 0 |
| `pnpm lint-translations:gamelib` | 26976 findings, 0 hard failures |
| `pnpm i18n-churn-guard` | clean |
| `npx prettier --check` over the written paths | pass (`public/locales/en/gamelib.json` is prettier-ignored) |
| `pnpm lint` | 0 errors; production PASS, tests PASS |
| `pnpm planning-gates` | 12/12 |
| `cargo clippy --workspace --all-targets` + `meta/clippyRatchet.cjs` (1.99.1) | PASS (darwin) |
| `pnpm exec vite build`, then `cargo check` of gamelib-shell | exit 0 |

The launch_watch goldens pass with their recordings unchanged; a miss is checked in exactly the three
named cases.

The Windows-only loop guard has its own test (`a_win32_look_that_read_the_game_is_not_reported_as_a_miss`).
It swaps in a counting miss reporter so the fresh RunningAppID read cannot cover for the guard, and it
was confirmed to fail with the guard removed. It runs on this Mac because the platform is a ctx field.

## Deviations from Plan

1. **[Rule 1] Fourth commit for a clippy error.** The plan's verify has no clippy step, so the no-op
   `as_ref` was found after Task 2 was committed (b846e77f3c).
2. **TDD gates share a commit.** Tasks 2 and 3 were run RED then GREEN (failures seen on assertions),
   with one commit per task as the dispatch asked.
3. **Commit trailer** reads `Claude Sonnet 5.6`, the model that did the work, not the `Claude Opus 5.6`
   the dispatch named.
4. **Two tests beyond the plan:** the win32 guard test above, and one that reads a real appmanifest
   through the production poll ops, since a faked reply would hide a wrong argument shape. The Fake's
   `defaultSteamPath` came in with Task 1, which needs it, not Task 2.

## Side effects in the worktree

The repo's `.husky/post-checkout` hook ran `pnpm i` and `pnpm download-helper-binaries` when a single
file was restored with `git checkout --`. It wrote only gitignored files. `graphify update .` was not run:
the worktree has no `graphify-out/`.

## Notes

- The new whole-watch tests use a 300 ms start window. A machine stalled for longer than that between
  the watch starting and the test acting on it could fail the Stop and poller cases.

## Known Stubs

None.

## Owed live checks (operator; none run here)

**Windows**
1. Play a game that Steam must update first, with an update longer than 90 s. Expect "Steam is updating
   ..." when Launching ends. While it runs, note `StateFlags`, `BytesToDownload` and `BytesDownloaded` in
   `steamapps\appmanifest_<appId>.acf`. If `StateFlags` has neither 0x100 nor 0x400 during the update and
   no bytes are left, the plain notice shows instead and the rule needs that new fact. During the same
   update, look at GameLib's Downloads view and note whether it shows Steam's own update, with or without
   progress; if it does not, file a todo.
2. The same with the update paused in Steam. The same notice is expected.
3. Sign Steam in to an account that does not own the game and press Play. Expect the different-account
   notice after 90 s, and no account name in `gamelib.log`.
4. Play a game for a few minutes and quit. Expect "last played this minute" in the footer and today's
   date in the tooltip.

**macOS**
1. Checks 1 and 3, with Mac Steam.
2. Play a game that runs from outside its install folder (a separate launcher). After 90 s the plain
   notice can appear although the game runs; report how often it happens.
3. After playing, compare `LastPlayed` in `localconfig.vdf` with the clock: does Mac Steam also write
   local time?

**Linux**
1. Checks 1 and 3, with Linux Steam.
2. The same `LastPlayed` comparison.

## Known limit

East of UTC, a skewed last-played value stays ahead of the clock for as long as the offset (13 h in
NZDT). For that time the line keeps saying "this minute", and afterwards it counts from too late a time.
West of UTC the same skew would put the value in the past, where it cannot be told from a true one.

## Self-Check: PASSED

`launch_miss.rs` exists, and 307ac1f989, 34792f136a, dbc071704f and b846e77f3c are ancestors of HEAD.

## After the verification

The two test warnings are closed (commits `c686799b57`, `2bfcf5a73d`, tests only): the watch tests no longer race a
300 ms window, and three breaks of the account check's production wiring now each turn a test red.
