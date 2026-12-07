---
created: 2026-11-28T07:59:03.000Z
title: "The quit dialog could name the running game when exactly one is running"
area: ui
files:
  - src/backend/quitHandler.ts
  - src-tauri/crates/gamelib-launch/src/lib.rs
  - src-tauri/crates/gamelib-launch/src/game/registry.rs
  - src/backend/i18nFallback.ts
severity: minor
platform: any
ready: code
found_by: "Deferred from quick 261128-r53, 2026-11-28: naming the game was the source todo's Idea, not its Problem"
---

## Problem

The quit dialog now says `A game is running. Quitting GameLib closes it. Quit anyway?`, but not which game. With two or
more games running, "closes it" is singular. The source todo is
`.planning/todos/completed/2026-11-28-quit-dialog-says-pending-operations-not-that-a-game-is-running.md`.

## Idea

What planning found:

- The Rust registry answers only a boolean today (`launch_games_running`).
- `Registry::games()` in `gamelib-launch` already lists the runs as `{ runner, key, ... }`, and the key is the app name
  at every launch site. No op exposes that list yet, so it needs a bounded registry-read channel answering
  `[{ runner, key }]` only.
- The title comes from the library managers. The runner `wine` maps to `sideload`.
- `tOrFallback` does not interpolate today and is shared with `protocol.ts`, so a named sentence needs a values path
  with `escapeValue: false` (the dialog is native text).
- Two or more runs could read "Several games are running. Quitting GameLib closes them."

## Constraints to keep

- `isGameRunning` stays the only gate for opening the dialog.
- A failed or malformed list read falls back to the unnamed sentence and never hides the dialog.
- `cancelId: 0` stays, so No, Esc and a transport failure still kill nothing.

## Resolution (quick 261204-l6w, 2026-12-04)

The plan was first written as 261204-djk in batch 261204-djg and was re-keyed to 261204-l6w unexecuted.

**Change.** A new bounded registry-read channel, `launch_games_list`, takes `[]` and answers the registry's game runs as
`[{ runner, key }]`, live runs then re-adopted ones. Each object has exactly those two fields: no pid, stamp, abort id
or start time, and no helper run. Before the install it answers `launch_games_list:not-ready`, and a wrong call answers
the fixed `launch_games_list:bad-args`. It is a `gamelib-launch` op beside `launch_games_running`, the shell arm
`rpc_launch_games_list`, `RUST_LAUNCH_GAMES_LIST` in the contract (226 to 227 channels), and the `gamesList` shim in
`launchrust/runner.ts`. The quit dialog now has three game sentences:

- `gamelib:box.quit.gameRunningNamed`: "{{title}} is running. Quitting GameLib closes it.", for one game with a title;
- `gamelib:box.quit.gamesRunning`: "Several games are running. Quitting GameLib closes them.", for two or more;
- the existing unnamed `gamelib:box.quit.gameRunning` for everything else.

`tOrFallback` gained an optional `values` argument that interpolates with `escapeValue: false` and passes the values as
`replace`, and falls back to the English default with the values put in by a one-pass replacer. Bootstrap gives the
quit handler two new deps: `runningGames` (the `gamesList` shim) and `gameTitle` (the library manager's
`getGame(key).getGameInfo().title`).

**Decisions.**

- Q-01: the channel is a new op beside `launch_games_running`, a read guarded like it (not a kill op), one registry read
  under one lock, kept on the 60 s transport bound and not in `UNBOUNDED_RUST_CHANNELS`. `launch_games_running` is
  unchanged and stays the gate.
- Q-02: the list is read only after `isGameRunning` resolved `true`. A rejected running-game read opens the dialog
  unnamed with no list read, because the transport just failed once and a second read would only add a second 60 s
  wait before the dialog. A quit with nothing running makes no list read.
- Q-03: the handler validates the reply (an array of non-null, non-array objects, each with a string `runner` and
  `key`). Anything else is unnamed. The shim stays one returned call.
- Q-04: the runner `wine` reads as `sideload` (as `funnel/session.rs` `matches_run` maps it), then distinct
  `{ runner, key }` pairs are counted: two or more is several, one is a title lookup, zero is unnamed. Two runs of the
  same game count as that one game and are named, because the user sees one game. The plan's advisory question stands
  as asked: should two registry runs of the same game read as that one game, named, or as "Several games are running"?
  If runs should be counted instead, only the distinct-pairs step in `quitHandler.ts` changes.
- Q-05: a title is looked up only for the five library runners, from `getGameInfo().title` with no app-name fallback.
  `resolveTitleForGame` is not used, because it falls back to the app name, which for Epic and sideload games is an id,
  and an id is worse than the unnamed sentence. A throw, a non-string or a blank title is unnamed. The title is trimmed
  and otherwise passed as typed.
- Q-06: both strings are in `public/locales/en/gamelib.json` only, written by `pnpm i18n`; `translation.json` is
  unchanged.
- Q-07: `tOrFallback` with two arguments makes the same `i18next.t(key, fallback)` call as before, so `protocol.ts` is
  untouched. A `$&` in a value stays literal in the fallback.
- Q-08: bridge hosting is unchanged. Alone it keeps its own text; beside a game the game sentence shows and no bridge
  sentence is added.

**Constraints kept.** `isGameRunning` is still the only gate, and the line
`if (isLocked || isRunning || isBridgeHosting || isGameRunning)` is unchanged. A failed or malformed read shows the
unnamed sentence and never hides the dialog. The buttons are still No at index 0 and Yes at index 1, and `cancelId: 0`
and the CR-04 block are unchanged, so No, Esc, window close and a dialog transport failure still end nothing.
`protocol.ts` and `translation.json` are unchanged.

**Verified.** Commits `3499ce144` (the channel and its shim) and `cb8871f13` (the dialog sentences, the values path
and the wiring). `cargo test -p gamelib-launch --lib`: 234 passed, 0 failed (230 at the djk planning base, plus the
four sanitize tests sibling 261204-l6v added). `--test stub_game`: 19 passed, with the list read over a real running
game and `[]` after the quit-kill. `--bin gamelib-shell launch_dispatch`: 66 passed (the `#[cfg(unix)]` re-adopted
survivor assertion runs only on CI). The five channel and shim jest suites: 656 passed before, 659 after.
`quitHandler`, `quitTeardownWiring` and the new `i18nFallback` suite: 29 passed before, 66 after; against the HEAD
sources the new tests failed 16. `diPhaseGates` and `nativeChannelOwnership`: 131 passed. The CR-04 tests of
`appShellFlows`: 3 passed. `pnpm i18n --fail-on-update` exits 0.

**Not verified live.** The named and several dialogs were proven by unit, shell and crate tests, not on a running
build. On Linux a title containing `%` shows as written because quick 261204-djh floored rfd at 0.16.1, whose GTK3
backend passes the message through a `"%s"` format, and `cargoFeatures.test.ts` pins that floor. The handler passes
the title unescaped, as `rpc_dialog_message`'s header in `dialogs.rs` requires, and a `quitHandler` test with
`100% %s` in a title proves it. That Linux path was not seen live either; djh's own pending live check,
`.planning/todos/pending/2026-12-04-rfd-gtk-percent-message-live-check-on-linux.md`, covers it.
