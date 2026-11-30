---
created: 2026-11-28T05:25:00.000Z
title: "The quit dialog says \"pending operations\" instead of saying a game is running and Yes closes it"
area: ui
files:
  - src/backend/quitHandler.ts
  - public/locales/en/translation.json
severity: minor
platform: any
ready: code
found_by: "Live check of 88-HUMAN-UAT item 2 on the dev build, 2026-11-28; operator: \"not great in terms of plain language\""
---

## Problem

Quitting GameLib while a game runs shows the generic text from `src/backend/quitHandler.ts`, key `box.quit.message`:

    There are pending operations, are you sure?

with the title "Exit". Choosing Yes ends the running game: its whole process tree is killed. The text says neither
of those things. "Pending operations" reads like a download or an install, and "are you sure" does not say what
happens.

The same dialog already has a plain, specific message for one case, `box.quit.bridgeHosting` ("A game is running
through the Steam bridge. Quitting GameLib ends any multiplayer session it is hosting. Quit anyway?").

## Idea

Choose the message from the state the handler already reads (`isGameRunning`, `isRunning`, `isLocked`,
`isBridgeHosting`):

- A game is running: say so and name it when there is exactly one, e.g. "SOMA is running. Quitting GameLib closes
  it. Quit anyway?"
- A download or install is running (`isLocked`): "A download is in progress. Quitting GameLib stops it. Quit anyway?"
- Both: name both.

Keep `cancelId: 0`, so a dismissal or a transport failure still means No. Buttons could say "Quit" and "Keep
playing" (or "Cancel") instead of Yes and No.

## Constraints to keep

- New strings go through `deps.t` with English defaults, and the i18n gates must stay green.
- Choosing No must stay the fail-safe (see the cancelId comment block in `quitHandler.ts`).

## Resolution (quick 261128-r53, 2026-11-28)

**Cause.** `handleExit` used one generic key, `box.quit.message` ("There are pending operations, are you sure?"), for
every state except bridge hosting alone. A running game, a download and both all got the same text, and the text named
neither what was running nor what Yes does.

**Change.** The message is now composed from the four values `handleExit` already reads, with no new read or dep. A
running game (`isGameRunning` true, or the registry read rejected) adds `gamelib:box.quit.gameRunning`: "A game is
running. Quitting GameLib closes it." A download (`isRunning` or `isLocked`) adds `gamelib:box.quit.download`: "A
download is in progress. Quitting GameLib stops it." The sentences are joined by single spaces in that order (game,
then download) and always end with `gamelib:box.quit.confirm`: "Quit anyway?". Bridge hosting with nothing else keeps
its existing `box.quit.bridgeHosting` text byte for byte. Each sentence goes through `deps.t` with its English default.

**Decisions.**

- Q-01: the buttons stay `No` / `Yes` and `cancelId` stays 0. The new message ends in "Quit anyway?", which Yes and No
  answer directly, and relabelling would have meant rewriting the load-bearing CR-04 block and sending a custom Cancel
  label through three dialog backends beside the fail-safe.
- Q-02: the strings live in `public/locales/en/gamelib.json`, not the `translation.json` the todo named, because the
  fork's own strings go in the `gamelib` namespace (the i18n churn guard enforces the split). The old
  `box.quit.message` stays in `translation.json` untouched.
- Q-03: the legacy lock file (`isLocked`) and the queue (`isRunning`) both choose the download sentence.
- Q-04: bridge hosting beside a game or a download adds no sentence of its own; the game and download sentences show.
  Alone it keeps its own text.
- Q-05: the game is not named (below).

**Not done: naming the game when exactly one is running.** This was the Idea, not the Problem, and it is NOT done here.
It is deferred, because the Rust registry answers only a boolean (`launch_games_running`), so naming needs a new
registry-list channel, a title lookup and interpolation in the shared `tOrFallback`. It is filed as
`.planning/todos/pending/2026-11-28-quit-dialog-could-name-the-running-game.md`. The unnamed sentence is correct
whenever a game runs.

**Constraints kept.** `cancelId: 0` and the CR-04 comment block are unchanged, so No, Esc, window close and a dialog
transport failure still kill nothing. The dialog gate is the same four-way OR. No new dep or read. `pnpm i18n
--fail-on-update` exits 0 and `translation.json` and `i18nFallback.ts` are unchanged.

**Verified.** Commit `d05fb5e0f`. `quitHandler.test.ts` plus the CR-04 describe of `appShellFlows.test.ts`: 17 passed
before, 21 passed after, 0 failed (the RED run failed 9, on the message only). `quitTeardownWiring` and `diPhaseGates`:
134 passed. Guard mutations (cancelId 1, `isGameRunning` dropped from the gate, lock not a download, sentence order
reversed, button labels swapped) each fail at least 3 tests.

## Seen again on the signed build (88.3-22, 2026-11-28)

On the signed v0.14.0 build the dialog read exactly "There are pending operations, are you sure?" with a game running
(88-HUMAN-UAT item 2, launch 3; R88F3). No new todo was filed for it.
