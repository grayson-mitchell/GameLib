---
phase: quick-261231-f3g
plan: 01
subsystem: steam bridge
tags: [steam-cloud, auto-cloud, bridge, game-page]
requires: []
provides:
  - ".bridge.autoCloud: whether Steam's app info lists save folders Steam syncs itself"
affects: [the game page's Steam route row, the bridge backfill on Refresh]
requirements: [QUICK-261231-f3g]
completed: 2026-12-31
status: complete
---

# Quick 261231-f3g: The game page says a bridged Auto-Cloud game's saves do not sync Summary

Worked inline from the todo, without a separate PLAN. Code: 9718af3225. The user chose the message only.

## What changed

- Steam's app info is read for `ufs.savefiles` where the bridge launch target is already read: at install, at Play and on a
  signed-in Refresh. A rule counts when it applies to Windows or names no platform. The answer is stored as `.bridge.autoCloud`.
- An answer with only the public half of the app info records nothing.
- Refresh now also asks about installed bridge games that have a launch target but no flag yet, once each.
- The Steam route tooltip on the game page gains one line, for a bridge install only. English only, recorded in the baseline.
- The golden recordings are unchanged; the two replays declare the new member.

## Limits

- A game installed before this shows the line after its next Play online or signed-in Refresh.
- The line is in the warning icon's tooltip, like the other bridge limits. The one-time launch notice does not mention it.
- The Binding of Isaac's only rule is a `serial.txt`, so the line overstates its case.

## Tests

gamelib-steambridge, gamelib-steamlaunch, gamelib-steambridge-cli and the shell's tests pass, with clippy and fmt clean on the
first two; tsc, eslint, prettier, the related jest suites and the translation checks pass. Not checked in the running app.
