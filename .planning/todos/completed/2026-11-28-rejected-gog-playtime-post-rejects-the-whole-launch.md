---
created: 2026-11-28T00:00:00.000Z
title: 'A rejected GOG playtime post rejects the whole launch: no recent game, no save upload, no done'
area: launch
severity: medium
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: funnel--gog-playtime-post-rejects).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

`updateGOGPlaytime` is awaited without a catch. When it rejects, the launch rejects: the recent-game write, the save upload and the final `done` status are skipped, so the renderer never hears the launch ended. The Rust funnel keeps this: a `failed` answer of the `update_gog_playtime` hook answers `Err("launch:gog-playtime:failed")` after the same events.

## Fix

Catch the post as the recent-game write is caught, log a warning and carry on to the save upload and `done`.

## Resolution (quick 261128-dta, 2026-11-28)

**Cause.** In the tail of `lead` in `funnel/run.rs`, the GOG block `map_err`ed the post's word into the launch's Err text
and returned it with `?`, as the TS awaited `updateGOGPlaytime` bare. That skipped the recent-game write, the save upload
and `done`. The play time, runs-for-me, presence and the blocker were already done by then.

**Change.** A failed post now writes a fixed Backend warning, `Posting playtime session to server failed for <title>
(<app>): <word>`. The tail goes on unchanged, and the Play answers as the game ended and is no longer a rejection; the old
text had no other caller. Every word gets the warning, `unavailable` included, because the TS always made the post. The
words are `sidecar` and `bad-reply` from the shell, and `failed` from the test double.

**Golden.** `funnel--gog-playtime-post-rejects` covers this exit. `golden/funnel/deltas.json` now records
`gog-playtime-failure-runs-the-tail`, and the replay gives that one case the warning and the tail of
`funnel--gog-playtime-posted`, whose scenario differs only in the post's answer. No recorded file is edited.
`a_rejected_gog_playtime_post_is_logged_and_the_tail_runs` pins the order, the warning, the play and the match. The golden
case has no cloud saves, so `a_rejected_gog_playtime_post_still_uploads_the_saves` scripts a rejected post over
`funnel--pairwise-05` and shows the upload still runs, against that golden's own recorded tail.

**TS side and `files:`.** `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS side
changes. The sidecar handler (`launchrust/funnelHooks.ts`) still rejects the call, which the shell maps to its fixed word;
it writes no error line of its own, so the funnel's warning is the line. `playtime.rs` needed no change: its session-end
write runs before the post.

**Verified.** `--test funnel` 10 to 12 passed, `--lib funnel::` 22 and `single_flight` 13 unchanged, clippy `-D warnings`
and `cargo fmt --check` clean. Code commit `377de65d6`.
