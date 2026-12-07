---
created: 2026-11-28T00:00:00.000Z
title: 'A game''s played time counts from before the save download, the engine step and the before script'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: funnel--native-legendary-plain, funnel--saves-download-rejects-logs-and-goes-on).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

`startPlayingDate` is taken before the cloud-saves download, the engine step and the before script, so the session added to `totalPlayed` includes all of them, and `Math.floor` truncates 90 s to 1 min. The runs-for-me record uses a second clock (`launchedAt`, taken right at the launch hook) so its signal is the time the game ran.

Copied as recorded in `funnel/run.rs` (`start_ms`) and `funnel/playtime.rs`.

## Fix

Take the play-time start right at the launch hook, as runs-for-me does, and decide whether the stored total should round rather than floor.

## Resolution (quick 261128-dtc, 2026-11-28)

**Cause.** `lead` in `funnel/run.rs` took the Play's instant before the cloud-saves download, the engine step and the
before script, and wrote `lastPlayed`/`totalPlayed` and the GOG post's session from it. `record_session_playtime` did the
same for a game the quit's kill ended and for a re-adopted game. `record_session_end` floored the sum. Only runs-for-me
counted from the launch hook.

**Change.** Every play-time write now counts from the launch hook's instant: the tail, the GOG post, the quit-kill and the
re-adopted game. `record_session_playtime` takes only that instant. The GOG post moved too because the GOG manager posts
whole minutes from the two instants, and `usePlayTime` adopts the server total when it is larger than the local one, so a
post counted from the Play press would put the pre-launch time back into the local total. `firstPlayed` keeps the Play's
instant: it is a date, not a duration. The launch record keeps its `launch_started_at_ms` field for the on-disk format.

**Rounding decision (made by the executor, not yet confirmed by the user; commit `b9064a3f8` reverts it alone).** The
stored total now rounds the session to the nearest minute, half up. Keeping the floor was rejected: every session loses up
to a minute, and a session under a minute counts nothing. Fractional minutes were rejected: the renderer and the GOG
server comparison read whole minutes. The GOG manager's own floor of the posted minutes is unchanged; a local total that
rounds is never below the server's floored total for the same sessions, so `usePlayTime`'s adopt-the-larger rule never
undoes it.

**Golden.** No recorded case shows the early start, because the TS recorder's clock moved only inside the launch hook, so
the start needed no delta. A `preLaunchMs` timing seam in `tests/funnel.rs` and two tests over `funnel--pairwise-05` prove
it. `golden/funnel/deltas.json` records `total-played-rounds-to-the-nearest-minute`, applied after checking each recorded
`totalPlayed` is the TS floor. `the_stored_total_rounds_the_session_to_the_nearest_minute` pins the rounding.
single_flight is unaffected. No recorded file is edited.

**TS side and `files:`.** `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS launcher side
changes. `funnel/run.rs` and `funnel/playtime.rs` carry the fix, with `funnel/session.rs` and `game/readopt.rs`.

**Verified.** `--test funnel` 13 to 15 after the start move and 16 after the rounding; `--lib funnel::` 22,
`single_flight` 13, `readopt` 17 and `stub_game` 15 unchanged; clippy and rustfmt clean. Commits `1176b1d86` (start) and
`b9064a3f8` (rounding).
