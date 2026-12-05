---
created: 2026-11-29T14:40:00.000Z
title: "The update cache keeps an old PICS time beside a target that came from the ACF, and reuses it as a PICS answer"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/updateDetection.ts
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
---

## Problem

`detectSteamUpdates` stores a Steam-registered app whose ACF says an update is pending with `targetBuild` read from the ACF
(`TargetBuildID`) and calls `cache.set(next, picsAt)` with `picsAt` undefined. `set` leaves any earlier PICS time in place. The
cache therefore holds a target that PICS never said, next to the time of a PICS answer that may have said something else.

On the next pass, if the ACF no longer shows a pending update and Steam is not running, the reuse test
(`cached.targetBuild && same branch and kind && now - picsAt < STEAM_UPDATE_PICS_TTL_MS`) passes on that pairing and the
ACF-derived target is reused as if PICS had returned it, for up to ten minutes from the older answer.

Found while porting the decision to `decide` (89-10). The effect is bounded (a badge built from the ACF target rather than a
fresh PICS read, inside the TTL) and no golden case records it, because the goldens never run a pending pass between two PICS
answers for one app.

## Copied, not fixed (D-20)

`decide` returns `pics_at: None` for the pending branch and `UpdateCache::set` leaves the recorded time, exactly as the TS does.

## Fix

Clear the app's PICS time when a pending-ACF decision is stored (or store the target's source beside it), then add a golden
case that runs pending between two PICS answers.

## Resolution (2026-12-03)

Fixed in quick 261203-qaq (RED `3e393f1f0`, fix `4159f95ea`). `Decision.pics_at` is now a three-way `PicsAt { Keep, Set,
Clear }` (introduced in `125d0004a`, with every existing arm mapped one for one), and the pending arm of `decide` answers
`PicsAt::Clear`: storing a pending-ACF decision removes the app's PICS time, so a time stands in the cache only while the
state's target is that PICS answer. The next pass that is not pending, with Steam not running, has `needs_pics` true and
takes the new answer's build. The "store the target's source beside it" alternative was not taken: a second field would need
every reader of `target_build` to check it, and the PICS time already is that marker.

The golden case the todo asks for could not be recorded: the updates oracle was deleted in 89-19. The pending-between-two-
answers run is instead `a_pending_pass_between_two_pics_answers_asks_pics_again` in `golden_updates.rs`, composed from three
recorded observations (`updates--registered-stale-build` step 0, `updates--acf-pending-target-differs` step 0 re-timed to
T0 + 500, and `updates--ttl-reuse-registered` step 1 at T0 + 1000 with the first case's PICS answer). It decides target 200
(the answer), not 300 (the ACF's). No recorded case moved, because every recorded pending pass has no earlier PICS time.

Evidence (Windows, `gamelib-steamlib` with `-j 2`). Before the fix: the composed test and the new unit test
`a_pending_pass_between_two_answers_clears_the_pics_time_so_the_next_pass_asks_again` failed with the time still T0, and
`registered_with_an_update_pending_is_stale_from_the_acf_alone` failed on `Keep` against `Clear`. After: the whole crate
passed, 166 tests, 0 failed (158 at the start of the quick task), with `golden updates: compared 45 floor 45`.

Owed, not run: a live update pass on any OS with a Steam game whose update goes pending and then clears inside ten minutes.
