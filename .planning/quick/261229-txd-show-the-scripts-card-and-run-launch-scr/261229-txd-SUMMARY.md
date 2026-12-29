---
phase: quick-261229-txd
plan: 01
subsystem: steam-launch
status: complete
tags: [steam-launch, steam-bridge, settings]
---

# A Steam game's scripts run when GameLib launches it

Commit `8f84b6b666`.

- The before script runs right before a bridged launch or a Mac-native launch without Steam. One that cannot be started ends the
  launch; a missing file also shows the funnel's dialog.
- The after script runs once per run: when the game ends, after a Stop, after the launch deadline, or when the launch did not start. When
  the game was relaunched by another process, it waits for that one. A game picked up after a crash still gets it.
- A new launch waits at most 60 s for the previous run's after script.
- A bridged game's script is told its bottle as the prefix; a native game's is told none.
- The Scripts card shows for a Steam game with a bridge install, or with Launch without Steam on where it applies. Otherwise it is hidden,
  and the saved paths stay. Other stores and the defaults are unchanged.

**Not run:** the after script when the end of a bridged game cannot be seen (process listing fails), and when GameLib quits first; see
`2026-12-29-steam-after-script-is-lost-when-gamelib-quits.md`.

Tests of the four crates, clippy, rustfmt, the two shell-source meta tests, the Settings tests, tsc, eslint and prettier pass. **Not
tried in the live app.** On Linux and Windows the card is now hidden for Steam games, because Launch without Steam is macOS only
(`2026-12-27-launch-without-steam-is-macos-only.md`). Planned and written inline, without the planner and executor agents.
