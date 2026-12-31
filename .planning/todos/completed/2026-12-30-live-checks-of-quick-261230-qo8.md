---
created: 2026-12-30
title: "Live checks of the Epic add-on and Comet dash fixes (261230-qo8)"
area: testing
severity: medium
platform: any
ready: live-gate
files:
  - .planning/quick/261230-qo8-fix-the-epic-add-on-and-comet-dash-todos/261230-qo8-SUMMARY.md
---

## Problem

The fixes pass automated tests on macOS. Neither has run in the app. Start the app again first (`pnpm tauri:dev`).

## Any system

- [x] Epic: open the install window of The Outer Worlds (`Rosemallow`) and press Install without touching the add-on switches. It
      is queued, and "Spacer's Choice Upgrade Path audience" is not listed. Cancel it.
- [x] GOG: start a game with Comet on (Endless Sky). Comet stays up, `runners/comet.log` has no `unexpected argument`, and the command
      line in `gamelib.log` shows the four flags with `=<redacted>` and no GOG name or id. A token that begins with a dash comes by
      chance; the stub test covers that case.

A refused install cannot be provoked by hand any more, so its message is covered by tests only.

## Closed 2026-12-30: both checks passed on macOS

- **Epic:** the first press queued the install and legendary started it with `--skip-dlcs`. No refused install is in `gamelib.log`. The
  cancel stopped it and removed its resume file. What the window listed is not in the log and was not reported separately.
- **GOG:** Comet started with Endless Sky, connected, and ran for 31 seconds until the game closed. `runners/comet.log` has no
  `unexpected argument`. The command line shows the four flags with `=<redacted>`, and none of the stored tokens, ids or names is in
  a log written in the last two hours. No stored token began with a dash, so that case rests on the stub test.
