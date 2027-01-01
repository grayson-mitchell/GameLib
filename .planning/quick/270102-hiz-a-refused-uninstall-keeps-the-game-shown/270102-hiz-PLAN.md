---
phase: quick-270102-hiz
plan: 01
type: execute
---

# A refused uninstall keeps the game shown as playing

Todo: `2027-01-01-a-refused-uninstall-shows-play-while-the-game-runs.md`. Planned and executed in one session, without subagents.

The renderer ignores `uninstalling` for a game it shows as playing, so its status is lost only to the refusal's `done`. Two are sent: by
`gamelib-steaminstall` (`send_done`) and by `gamelib-app` (`RunEnd::Stopped` and `Failed`). Send neither while the game is shown as playing. The
shell already knows that from the status frames (`play_time::GameEnds`).

1. `GameEnds::is_playing`, reached through the `Frontend` port and the `UninstallPorts` port.
2. Skip the `done` of an uninstall that did not happen when it answers true.
3. Tests in each crate and in the shell, for the native and the bridge refusal.
