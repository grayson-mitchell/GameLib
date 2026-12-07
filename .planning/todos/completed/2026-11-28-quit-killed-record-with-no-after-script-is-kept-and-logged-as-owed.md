---
created: 2026-11-28T05:00:00.000Z
title: "A quit-killed launch with no after script keeps its record and logs a script as owed"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/game/record.rs
severity: minor
platform: any
ready: code
found_by: "Live check of 88-HUMAN-UAT item 3 on the dev build, 2026-11-28 (SOMA, legendary, no after-launch script)"
---

## Problem

A re-adopted game was ended by GameLib's Quit (Yes in the running-game dialog). `gamelib.log` said:

    Emu was ended by the quit; its after script is owed to the next start

SOMA has no after-launch script (`afterLaunchScriptPath` is `""` in `GamesConfig/Emu.json`). The record left in
`launches/legendary-Emu.json` was `"state":"quitKilled"` with `"afterScript":null`. So the line names a script that
does not exist. The record also stays on disk until the next start, which removes it as having nothing to do.

The line comes from `game/readopt.rs` (the `session.quit_killed()` branch, about line 463). The record is kept
because only an explicit `finish()` after the after script removes it (88.3-07). The funnel's own quit-kill tail in
`funnel/run.rs` (about line 668) is worth checking for the same wording.

## Idea

When the record's `afterScript` is `None`, a quit-kill owes nothing. Remove the record at the kill, as `finish()`
would, and log a line without the "owed" claim, such as `{app_name} was ended by the quit`. Keep the record and the
present wording only when a script is really owed.

## Constraints to keep

- Play time is already recorded at the kill, so removing the record must not re-record it at the next start.
- The kill happens inside the 5 s exit budget, so removal is one bounded file operation.
- Lines in `gamelib.log` carry no path, pid or captured text.

## Resolution (quick 261128-dth, 2026-11-28)

**Cause.** The quit's kill hook (`record::mark_quit_killed` through `LaunchSessions::quit_killed_record`) rewrote every
quit-killed record as `quitKilled`, whether or not it carried an after script. Only `SessionGuard::finish` removes a
record, and a quit-killed session never reaches it (88.3-07). Both quit-killed tails then wrote the owed line
unconditionally: the re-adopted game's (`game/readopt.rs`) and the funnel's own (`funnel/run.rs`, which the todo asked
to check and which had the same wording).

**Change.** `quit_killed_record` now answers `QuitKilledRecord::Owed` or `QuitKilledRecord::OwesNothing`. `Owed` is a
record that carries an after script: it is rewritten as `quitKilled`, so D-31's next-boot script still runs.
`OwesNothing` is a record with none: the session lets go of it and `mark_quit_killed` removes the file with
`remove_record`, one bounded regular-file delete in the existing kill hook inside the 5 s exit budget, with no new task,
timer or spawn. `owes_after_script()` (on `LaunchSessions` and `SessionGuard`) picks each tail's line. A launch that owes
nothing logs `{app_name} was ended by the quit` (re-adopted) or `{title} ({app_name}) was ended by the quit` (funnel). One
that owes a script keeps the present wording. "Owed" is the record's own `afterScript`: a record written without its
script (too large), or never written, makes no owed claim either, because the next start could not run a script it does
not hold.

**Constraints kept.** Play time is recorded once, at the kill, before the record is touched. The next start finds no
record and records nothing: the new readopt test runs it and checks both stored values. A record an earlier build left as
`quitKilled` with no script (the one this todo found) is still removed by the next start's `owed_script` `None` arm, which
is unchanged. The new lines and the `Launch record not removed ({word})` warning carry no path, pid or captured text.

**Golden.** No recorded funnel case drives the quit-kill, so no delta and no fixture changed. The proof is the two new
tests, one per path, and the owed line now pinned exactly in the two existing quit-kill tests.

**Verified.** `--test readopt` 17 to 18 and `--test stub_game` 15 to 16; `--test funnel` (18), `--test single_flight` (18),
`--lib funnel::` (22) and `--lib game::record` (3) unchanged; clippy `-D warnings` and `cargo fmt --check` clean. Guard
mutations (always-owed record, always or never the owed line) each fail the test that pins them. Commits `ab14924f9`
(re-adopted path) and `219309a85` (funnel path).
