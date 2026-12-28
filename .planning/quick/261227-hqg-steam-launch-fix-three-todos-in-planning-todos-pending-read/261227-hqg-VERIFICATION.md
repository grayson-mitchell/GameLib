---
phase: quick-261227-hqg
verified: 2026-12-27T03:43:16Z
status: passed
score: 7/7 must-haves verified
covered_files:
  [
    ".planning/quick/261227-hqg-steam-launch-fix-three-todos-in-planning-todos-pending-read/261227-hqg-PLAN.md",
    ".planning/quick/261227-hqg-steam-launch-fix-three-todos-in-planning-todos-pending-read/261227-hqg-SUMMARY.md",
    "meta/i18nCatalogPresenceBaseline.json",
    "public/locales/en/gamelib.json",
    "src-tauri/crates/gamelib-steamfiles/src/readers.rs",
    "src-tauri/crates/gamelib-steamfiles/tests/readers.rs",
    "src-tauri/crates/gamelib-steamlaunch/src/ctx.rs",
    "src-tauri/crates/gamelib-steamlaunch/src/direct.rs",
    "src-tauri/crates/gamelib-steamlaunch/src/launch_miss.rs",
    "src-tauri/crates/gamelib-steamlaunch/src/lib.rs",
    "src-tauri/crates/gamelib-steamlaunch/src/prod.rs",
    "src-tauri/crates/gamelib-steamlaunch/src/watch.rs",
    "src-tauri/crates/gamelib-steamlaunch/tests/golden_direct_launch.rs",
    "src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs",
    "src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs",
    "src/common/types/steam.ts",
    "src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx",
    "src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx",
    "src/frontend/screens/Game/GamePage/__tests__/playTimeSummary.test.ts",
    "src/frontend/screens/Game/GamePage/playTimeSummary.ts",
    "src/frontend/screens/Game/GamePage/usePlayTime.ts",
    "src/frontend/state/SteamRequestNotice.ts",
    "src/frontend/state/__tests__/SteamRequestNotice.test.ts",
  ]
covered_digest: "v4:sha256:09e1b1ebc99871cee81e07089dde6b1deff8d6c55e8b7f7075b0113d8ce7f2eb"
behavior_unverified: 0
overrides_applied: 0
---

# Quick 261227-hqg Verification Report

**Item goal:** fix three Steam launch todos (launch held by an update, launch under another account,
last-played time in the future), never log or show a Steam account name, add regression tests.
**Status:** passed, with two warnings in the tests. **Re-verification:** no.

Verified on macOS. HEAD moved from 8c580122bb to d547a6d8d4 during the run; none of the item's files
differ between the two. SUMMARY claims were not used as evidence.

## Observable truths

| # | Truth | Status | Tests that would fail if it were untrue |
| - | ----- | ------ | --------------------------------------- |
| 1 | Window ends during an update: "updating" notice | VERIFIED | `watch::tests::a_window_that_ends_during_an_update_says_so`, `the_update_is_read_from_the_manifest_under_the_steam_root`, `launch_miss::tests::a_running_update_is_updating_whatever_the_counters_say`, `a_pending_update_is_updating_only_with_bytes_left`, the `launch-steam-updating` component test. Real ACF behaviour is unmeasured (owed live check) |
| 2 | Another account: notice says the accounts differ | VERIFIED | `another_account_is_said_without_a_name_or_an_id`, `a_different_account_is_named_before_a_pending_update`, the reader tests, the component test. **No test covers the production source of GameLib's id** (warning 2); that part was checked by reading |
| 3 | Otherwise: plain notice, also when an account cannot be read | VERIFIED | `a_window_that_ends_with_no_manifest_says_the_game_did_not_start`, `an_account_that_cannot_be_read_gives_the_plain_notice`, `equal_or_unknown_accounts_never_count_as_another_account`, the three golden miss cases |
| 4 | Stopped, handed back, playing or not watchable: no notice | VERIFIED | `a_stop_during_the_window_gives_no_notice`, `a_game_the_poller_reports_as_the_window_ends_gives_no_notice` (win32 arm), the golden launch_watch cases outside the three miss cases (stop, hand-back, playing, no install folder). The direct-launch follow has no test; it cannot reach the report because `finish` requires `launching_sent` (watch.rs:1545) |
| 5 | No notice while RunningAppID names this game | VERIFIED | `a_game_steam_reports_running_gives_no_notice`, `a_win32_look_that_read_the_game_is_not_reported_as_a_miss` |
| 6 | No account name or SteamID in log, payload or UI | VERIFIED | `another_account_is_said_without_a_name_or_an_id` (exact payload, plus every log record at Trace). Traced too: the reader returns `Option<u64>`, `notice_kind` returns a constant, the only new log line is appId and kind, and the readers used have no log calls |
| 7 | A future Steam last-played shows as now and today | VERIFIED | `playTimeSummary.test.ts` for the cap. **None** for `usePlayTime.ts` passing the real clock; checked by reading (line and tooltip both read `facts.lastPlayedMs`) |

**Score:** 7/7.

## Artifacts and key links

All four artifacts exist, carry the required string and are used (`verify.artifacts`: 4/4).

`verify.key-links` reported 0/4 with "Target not referenced in source". That is its literal path
match; all four links are present by reading: `watch.rs:69` and `:1589` to `launch_miss`;
`launch_miss.rs:126` to `direct::emit_notice` (`direct.rs:1243`, channel `steamRequestNotice`); the
component reads `useSteamRequestNotice` (`index.tsx:217`); `usePlayTime.ts` calls `playTimeFacts`
with `nowMs`.

Only `play.rs` native route and the adoption gate start the watch. Bridged and bottled launches do
not, and the direct-launch follow cannot report a miss.

## Runs

| Command | Result |
| ------- | ------ |
| `cargo test --locked -p gamelib-steamfiles -p gamelib-steamlaunch` | exit 0; 494 passed, 0 failed (33 targets); 23 launch_watch goldens compared |
| jest, the five files the plan names | exit 0; 200/200 |
| Probes on a /tmp copy, darwin, linux and win32 ctx | second Play: one notice; shutdown in the window: none; already running (poller reports): none; flags 518 and 1538 with bytes left: updating; flags 6 or 4 with no bytes left, and an undecodable ACF reply: plain |
| Mutations on the copy | removing the RunningAppID re-read, or `not_detected &&`, fails the expected tests; see warning 2 for the ones that survive |
| Added lines searched for TBD, FIXME, XXX, TODO, HACK | none |

## Findings

No blockers.

### Warning 1: two timing tests can fail on a slow runner

`src-tauri/crates/gamelib-steamlaunch/src/watch.rs:2397-2407` (`a_stop_during_the_window_gives_no_notice`)
and `:2410-2422` (`a_game_the_poller_reports_as_the_window_ends_gives_no_notice`). Both act from the
test thread after `wait_decided`, inside a 300 ms window (`SHORT`, `:2270`). With a 400 ms sleep
added before the action, both failed (`cancel_watch(..).cancelled` false; darwin frames
`["launching","done"]`). The other whole-watch tests passed under the same sleep.

Fix, tried on the copy with the same 400 ms stall (both passed):

- Stop case: use `start_window: LIMIT * 2`. A cancel ends the watch within one 100 ms slice, so the
  test stays fast.
- Poller case: do not set the poller from the test thread. Give `Fake` a flag that makes
  `LAST_APP_ID` answer 0 on its first read (`decide_launching`) and the appId after. No test-thread
  timing is left.
- Also worth doing: every whole-watch test relies on the default 1 s `decide_wait` (`:480`) to see
  `launching`. Set it to something large in those tests.

The darwin arm of the poller test ends through the hand-back at the next look, not at the window's
end; only the win32 arm exercises `finish`'s poller read.

### Warning 2: the production account wiring has no test

`watch.rs:534-537` (`WatchHost::new`), `prod.rs:271-277` (`persisted_steam_id64`), `ctx.rs:94` (the
shared notice seq). With `WatchHost::new` wired to `|| None`, `persisted_steam_id64` returning
`None`, and a separate `NoticeSeq` passed, all 335 `gamelib-steamlaunch` tests still passed. The
wiring is correct today. A later break would silently turn the other-account notice into the plain
one.

### Info

1. **Library sort still uses the raw future value** (`src/frontend/screens/Library/librarySort.ts:209`).
   It shows no time, but "Last played" sorting can put a skewed Steam game above games played more
   recently, for up to the offset. The plan left this out on purpose. No other place shows Steam's
   last-played: only the game page footer and tooltip.
2. **A late start leaves a stale notice.** A game that starts after 90 s (Steam cold start, a launch
   options dialog left open) has nothing retracting the notice, and its countdown waits until GameLib
   is in front, so "doesn't seem to have started" can appear after playing. True when pushed.
3. **"Updating" also covers a stalled update.** `is_update_running` includes 0x400 UpdateStarted and
   outranks the account (`launch_miss.rs:42`). Paused is expected by live check 2. Whether a failed
   update (disk full) keeps the bit is not known.
4. **Narrow race** (`watch.rs:1554-1589`): the report runs after `done` and after the watch leaves the
   registry, and does file and process reads. A Play or Stop inside that interval would still be
   followed by the old notice. Found by tracing, not reproduced.
5. **macOS game outside its install folder:** the plain notice can show while it runs. Accepted by the
   plan; hence the soft wording.
6. The `shutting_down` check in `missed` (`launch_miss.rs:116`) and `!running_at_play`
   (`watch.rs:1163`) have no failing test; `finish`'s own conditions already cover the ordinary paths.

## Owed live checks (operator; none run here)

These do not change the status.

**Windows:** (1) Play a game with an update longer than 90 s; expect "Steam is updating ..."; record
`StateFlags`, `BytesToDownload`, `BytesDownloaded`, and whether the Downloads view shows Steam's
update (file a todo if not). (2) The same with the update paused. (3) Steam signed in to a non-owning
account; expect the different-account notice and no account name in `gamelib.log`. (4) Play and quit;
expect "last played this minute" and today's date.

**macOS:** checks 1 and 3; a game running from outside its install folder; compare `LastPlayed` with
the clock.

**Linux:** checks 1 and 3; the `LastPlayed` comparison.

**Known limit:** east of UTC a skewed value reads "this minute" for up to the offset, then counts from
too late a time.

## Not confirmed

- What Steam's ACF holds during an update that a launch started (never measured). If it has neither
  0x100 nor 0x400 and no bytes left, the plain notice shows.
- Anything on a real Windows or Linux machine; those paths ran here through `ctx.platform`.
- The SUMMARY's `pnpm test`, codecheck, lint, clippy, fmt, prettier and planning-gates results were
  not re-run.

_Verifier: Claude (gsd-verifier)_
